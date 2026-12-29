//! The outputs of Windows: WASAPI, with cpal.

use std::any::Any;
use std::time::Duration;

use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{BufferSize, Device, ErrorKind, FromSample, OutputCallbackInfo, SampleFormat, SizedSample, StreamConfig};

use super::{Output, Silence};
use crate::player::Plug;

/// Time that Windows has to open an output.
const PATIENCE: Duration = Duration::from_secs(2);

pub fn outputs() -> Result<Vec<Output>, Silence> {
    let host = cpal::default_host();
    let usual = host.default_output_device().and_then(|device| device.id().ok());
    let about = |device: Device| {
        let id = device.id().ok()?;
        let name = device.description().ok()?.name().to_owned();
        Some(Output { is_usual: usual.as_ref() == Some(&id), id: id.to_string(), name })
    };
    let outputs: Vec<_> = host.output_devices().map_err(|error| reason(&error))?.filter_map(about).collect();
    if outputs.is_empty() { Err(Silence::NoOutput) } else { Ok(outputs) }
}

/// A stream on the usual output fails when Windows uses another one: it is then opened again.
pub fn open(output: Option<&str>, plug: &Plug) -> Result<Box<dyn Any>, Silence> {
    let host = cpal::default_host();
    let device = match output {
        Some(id) => id.parse().ok().and_then(|id| host.device_by_id(&id)),
        None => host.default_output_device(),
    };
    let device = device.ok_or(Silence::NoOutput)?;
    let usual = device.default_output_config().map_err(|error| reason(&error))?;
    // The rate of the video first: Windows changes it better than a line between two samples.
    let own = StreamConfig { channels: 2, sample_rate: plug.rate, buffer_size: BufferSize::Default };
    let mut silence = Silence::Refused;
    for config in [own, usual.config()] {
        for format in [usual.sample_format(), SampleFormat::F32, SampleFormat::I16, SampleFormat::I32] {
            let stream = match format {
                SampleFormat::F32 => start::<f32>(&device, config, plug),
                SampleFormat::I16 => start::<i16>(&device, config, plug),
                SampleFormat::I32 => start::<i32>(&device, config, plug),
                _ => continue,
            };
            match stream {
                Ok(stream) => return Ok(Box::new(stream)),
                Err(error) => silence = reason(&error),
            }
        }
    }
    Err(silence)
}

fn start<T: SizedSample + FromSample<f32>>(
    device: &Device,
    config: StreamConfig,
    plug: &Plug,
) -> Result<cpal::Stream, cpal::Error> {
    let (samples, errors) = (plug.clone(), plug.clone());
    let mut levels = Vec::new();
    let stream = device.build_output_stream(
        config,
        move |out: &mut [T], about: &OutputCallbackInfo| {
            let times = about.timestamp();
            let delay = times.playback.checked_duration_since(times.callback).unwrap_or_default();
            levels.resize(out.len(), 0.0);
            samples.fill(&mut levels, usize::from(config.channels), config.sample_rate, delay);
            out.iter_mut().zip(&levels).for_each(|(out, &level)| *out = T::from_sample(level));
        },
        move |error: cpal::Error| match error.kind() {
            // The sound goes on.
            ErrorKind::Xrun | ErrorKind::RealtimeDenied | ErrorKind::DeviceChanged => {}
            _ => errors.fail(),
        },
        Some(PATIENCE),
    )?;
    stream.play()?;
    Ok(stream)
}

fn reason(error: &cpal::Error) -> Silence {
    match error.kind() {
        ErrorKind::DeviceNotAvailable | ErrorKind::HostUnavailable | ErrorKind::StreamInvalidated => Silence::NoOutput,
        _ => Silence::Refused,
    }
}
