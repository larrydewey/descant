//! The speakers, microphone and MIDI keyboards of this machine.
use crate::sound::{Band, Msg, Status};
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{FromSample, Sample, SampleFormat, SizedSample};
use std::sync::{
    atomic::{AtomicBool, Ordering},
    mpsc, Arc, Mutex,
};
use std::thread;

/// Keeps a stream open on a thread of its own until dropped.
pub struct Open {
    quit: Option<mpsc::Sender<()>>,
    thread: Option<thread::JoinHandle<()>>,
}
impl Drop for Open {
    fn drop(&mut self) {
        self.quit.take();
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}
fn hold<X: Send + 'static>(
    f: impl FnOnce() -> Result<(cpal::Stream, X), String> + Send + 'static,
) -> Result<(Open, X), String> {
    let (quit, wait) = mpsc::channel::<()>();
    let (tx, rx) = mpsc::channel();
    let thread = thread::Builder::new()
        .name("descant-audio".into())
        .spawn(move || match f() {
            Ok((stream, x)) => {
                let _ = tx.send(Ok(x));
                let _ = wait.recv();
                drop(stream);
            }
            Err(e) => {
                let _ = tx.send(Err(e));
            }
        })
        .map_err(|e| e.to_string())?;
    let x = rx.recv().map_err(|e| e.to_string())??;
    let open = Open {
        quit: Some(quit),
        thread: Some(thread),
    };
    Ok((open, x))
}
pub struct Speakers {
    _open: Open,
    pub tx: mpsc::Sender<Msg>,
    pub rate: u32,
    /// Set when the sound card has gone away.
    pub lost: Arc<AtomicBool>,
}
impl Speakers {
    pub fn open(status: Arc<Status>) -> Result<Speakers, String> {
        let lost = Arc::new(AtomicBool::new(false));
        let gone = lost.clone();
        let (open, (tx, rate)) = hold(move || {
            let d = cpal::default_host()
                .default_output_device()
                .ok_or("no speakers were found")?;
            let c = d.default_output_config().map_err(|e| e.to_string())?;
            let rate = c.sample_rate();
            let format = c.sample_format();
            let mut c: cpal::StreamConfig = c.into();
            // Short enough that a key press sounds at once; not every driver allows choosing.
            c.buffer_size = cpal::BufferSize::Fixed(512);
            let go = |c: cpal::StreamConfig| {
                let (tx, rx) = mpsc::channel();
                let band = Band::new(rate, rx, status.clone());
                let gone = gone.clone();
                match format {
                    SampleFormat::F32 => out::<f32>(&d, c, band, gone),
                    SampleFormat::I16 => out::<i16>(&d, c, band, gone),
                    SampleFormat::I32 => out::<i32>(&d, c, band, gone),
                    SampleFormat::U8 => out::<u8>(&d, c, band, gone),
                    x => Err(format!("the speakers use an unusual format ({x})")),
                }
                .map(|s| (s, (tx, rate)))
            };
            let mut plain = c;
            plain.buffer_size = cpal::BufferSize::Default;
            go(c).or_else(|_| go(plain))
        })?;
        Ok(Speakers {
            _open: open,
            tx,
            rate,
            lost,
        })
    }
}
fn out<S: SizedSample + FromSample<f32>>(
    d: &cpal::Device,
    c: cpal::StreamConfig,
    mut band: Band,
    gone: Arc<AtomicBool>,
) -> Result<cpal::Stream, String> {
    let ch = c.channels as usize;
    let mut buf: Vec<f32> = vec![];
    let s = d
        .build_output_stream(
            c,
            move |o: &mut [S], _: &cpal::OutputCallbackInfo| {
                buf.resize(o.len(), 0.0);
                band.fill(&mut buf, ch);
                for (a, b) in o.iter_mut().zip(&buf) {
                    *a = S::from_sample(*b);
                }
            },
            move |e| failed(e, &gone),
            None,
        )
        .map_err(|e| e.to_string())?;
    s.play().map_err(|e| e.to_string())?;
    Ok(s)
}
fn failed(e: cpal::Error, gone: &AtomicBool) {
    use cpal::ErrorKind::*;
    if !matches!(e.kind(), DeviceChanged | Xrun | RealtimeDenied) {
        gone.store(true, Ordering::Relaxed);
    }
}

/// Sound from the microphone, mixed to one channel. Kept in memory only.
pub struct Microphone {
    _open: Open,
    pub heard: Arc<Mutex<Vec<f32>>>,
    pub rate: u32,
}
impl Microphone {
    pub fn open() -> Result<Microphone, String> {
        let heard = Arc::new(Mutex::new(vec![]));
        let to = heard.clone();
        let (open, rate) = hold(move || {
            let d = cpal::default_host()
                .default_input_device()
                .ok_or("no microphone was found")?;
            let c = d.default_input_config().map_err(|e| e.to_string())?;
            let (rate, format) = (c.sample_rate(), c.sample_format());
            let c: cpal::StreamConfig = c.into();
            match format {
                SampleFormat::F32 => listen::<f32>(&d, c, to),
                SampleFormat::I16 => listen::<i16>(&d, c, to),
                SampleFormat::I32 => listen::<i32>(&d, c, to),
                x => Err(format!("the microphone uses an unusual format ({x})")),
            }
            .map(|s| (s, rate))
        })?;
        Ok(Microphone {
            _open: open,
            heard,
            rate,
        })
    }
}
fn listen<S: SizedSample>(
    d: &cpal::Device,
    c: cpal::StreamConfig,
    to: Arc<Mutex<Vec<f32>>>,
) -> Result<cpal::Stream, String>
where
    f32: FromSample<S>,
{
    let ch = c.channels.max(1) as usize;
    // Ten minutes is far more than anyone hums at once.
    let most = c.sample_rate as usize * 600;
    let s = d
        .build_input_stream(
            c,
            move |i: &[S], _: &cpal::InputCallbackInfo| {
                let mut v = to.lock().unwrap();
                if v.len() < most {
                    v.extend(i.chunks(ch).map(|f| {
                        f.iter().map(|x| f32::from_sample(*x)).sum::<f32>() / f.len() as f32
                    }));
                }
            },
            |_| {},
            None,
        )
        .map_err(|e| e.to_string())?;
    s.play().map_err(|e| e.to_string())?;
    Ok(s)
}

/// Listens to every MIDI keyboard that is plugged in, including ones plugged in later.
pub struct Keyboards {
    links: Vec<(String, midir::MidiInputConnection<()>)>,
}
impl Keyboards {
    pub fn new() -> Keyboards {
        Keyboards { links: vec![] }
    }
    pub fn names(&self) -> Vec<String> {
        self.links.iter().map(|l| l.0.clone()).collect()
    }
    /// Look again. `to` gets each message straight away, on the driver's own thread.
    pub fn scan(&mut self, to: &Arc<dyn Fn([u8; 3]) + Send + Sync>) {
        let Ok(look) = midir::MidiInput::new("Descant") else {
            return;
        };
        let ports: Vec<_> = look
            .ports()
            .into_iter()
            .filter_map(|p| Some((look.port_name(&p).ok()?, p)))
            .filter(|(n, _)| !n.contains("Through") && !n.contains("Descant"))
            .collect();
        self.links.retain(|l| ports.iter().any(|p| p.0 == l.0));
        for (name, port) in ports {
            if self.links.iter().any(|l| l.0 == name) {
                continue;
            }
            let Ok(input) = midir::MidiInput::new("Descant") else {
                continue;
            };
            let to = to.clone();
            let link = input.connect(
                &port,
                "keys",
                move |_, m, _| {
                    if m.len() >= 2 && (0x80..0xC0).contains(&m[0]) {
                        to([m[0] & 0xF0, m[1], m.get(2).copied().unwrap_or(0)]);
                    }
                },
                (),
            );
            if let Ok(l) = link {
                self.links.push((name, l));
            }
        }
    }
}
impl Default for Keyboards {
    fn default() -> Self {
        Self::new()
    }
}
