//! The sound card of the computer: what the sound can go to, and how a video is heard there.

#[cfg(test)]
pub mod desk;
#[cfg(target_os = "linux")]
mod pulse;
#[cfg(windows)]
mod windows;

use std::any::Any;

use crate::player::Plug;

/// Something that the sound can go to: loudspeakers, headphones, a screen.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Output {
    /// Always the same for the same output, to find it again another day.
    pub id: String,
    /// What the computer calls it.
    pub name: String,
    /// The one that the computer uses for the programs that choose nothing.
    pub is_usual: bool,
}

/// Why nothing is heard.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Silence {
    /// Neither PulseAudio nor PipeWire.
    #[cfg(target_os = "linux")]
    NoServer,
    #[cfg(target_os = "linux")]
    NoAnswer,
    NoOutput,
    /// The output does not take the sound.
    Refused,
    /// The sound of the video itself cannot be read.
    Unreadable,
}

/// What has the outputs: the computer, or a false one in the tests.
pub trait Cards: Send + Sync {
    /// The outputs that are there now. It can take two seconds, so it is not for the thread of the window.
    fn outputs(&self) -> Result<Vec<Output>, Silence>;

    /// Opens an output, or the usual one, and plays what the plug gives until the answer is dropped. The usual one
    /// follows the computer when it uses another one, or fails and is opened again.
    fn open(&self, output: Option<&str>, plug: &Plug) -> Result<Box<dyn Any>, Silence>;
}

/// The outputs of this computer.
pub struct Computer;

impl Cards for Computer {
    #[cfg(windows)]
    fn outputs(&self) -> Result<Vec<Output>, Silence> {
        windows::outputs()
    }

    #[cfg(windows)]
    fn open(&self, output: Option<&str>, plug: &Plug) -> Result<Box<dyn Any>, Silence> {
        windows::open(output, plug)
    }

    #[cfg(target_os = "linux")]
    fn outputs(&self) -> Result<Vec<Output>, Silence> {
        pulse::outputs(&pulse::sockets())
    }

    #[cfg(target_os = "linux")]
    fn open(&self, output: Option<&str>, plug: &Plug) -> Result<Box<dyn Any>, Silence> {
        Ok(Box::new(pulse::open(output, plug, &pulse::sockets())?))
    }
}
