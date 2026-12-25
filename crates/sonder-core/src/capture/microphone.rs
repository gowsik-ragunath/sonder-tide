use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::thread;
use std::time::Duration;

use anyhow::{anyhow, Result};
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{FromSample, Sample, SampleFormat, SizedSample};

use crate::capture::synthetic;
use crate::capture::AudioSlot;

pub fn spawn_microphone(slot: Arc<AudioSlot>, stop: Arc<AtomicBool>, device_index: usize) {
    if let Err(error) = thread::Builder::new()
        .name("microphone-capture".into())
        .spawn(move || {
            if let Err(error) = capture_loop(&slot, &stop, device_index) {
                slot.set_error(format!("Microphone capture failed: {error}"));
            }
        })
    {
        eprintln!("[sonder] could not start microphone worker: {error}");
    }
}

fn capture_loop(slot: &Arc<AudioSlot>, stop: &AtomicBool, device_index: usize) -> Result<()> {
    let host = cpal::default_host();
    let device = host
        .input_devices()
        .map_err(|error| anyhow!(error.to_string()))?
        .nth(device_index)
        .ok_or_else(|| anyhow!("microphone device {device_index} no longer exists"))?;

    let supported = device
        .default_input_config()
        .map_err(|error| anyhow!(error.to_string()))?;
    let sample_format = supported.sample_format();
    let config: cpal::StreamConfig = supported.into();
    let channels = config.channels.max(1) as usize;
    let sample_rate = config.sample_rate.0;
    slot.set_sample_rate(sample_rate);

    let err_slot = Arc::clone(slot);
    let err_fn = move |error: cpal::StreamError| {
        err_slot.set_error(format!("Microphone stream error: {error}"));
    };

    let data_slot = Arc::clone(slot);
    let stream = match sample_format {
        SampleFormat::F32 => device.build_input_stream(
            &config,
            move |data: &[f32], _| push_mono(data, channels, &data_slot),
            err_fn,
            None,
        ),
        SampleFormat::I16 => device.build_input_stream(
            &config,
            move |data: &[i16], _| push_mono(data, channels, &data_slot),
            err_fn,
            None,
        ),
        SampleFormat::U16 => device.build_input_stream(
            &config,
            move |data: &[u16], _| push_mono(data, channels, &data_slot),
            err_fn,
            None,
        ),
        SampleFormat::I32 => device.build_input_stream(
            &config,
            move |data: &[i32], _| push_mono(data, channels, &data_slot),
            err_fn,
            None,
        ),
        other => return Err(anyhow!("unsupported microphone sample format {other:?}")),
    }
    .map_err(|error| anyhow!(error.to_string()))?;

    stream
        .play()
        .map_err(|error| anyhow!("could not start microphone stream: {error}"))?;

    while !stop.load(Ordering::Relaxed) {
        thread::sleep(Duration::from_millis(50));
    }

    drop(stream);
    Ok(())
}

fn push_mono<T>(data: &[T], channels: usize, slot: &AudioSlot)
where
    T: SizedSample + Copy,
    f32: FromSample<T>,
{
    let mut mono = Vec::with_capacity(data.len() / channels.max(1));
    for frame in data.chunks(channels.max(1)) {
        let mut sum = 0.0f32;
        for sample in frame {
            sum += f32::from_sample(*sample);
        }
        mono.push(sum / channels as f32);
    }
    slot.push(&mono);
}

pub fn list_microphones() -> Vec<(String, String)> {
    let host = cpal::default_host();
    match host.input_devices() {
        Ok(devices) => devices
            .enumerate()
            .filter_map(|(index, device)| device.name().ok().map(|name| (index.to_string(), name)))
            .collect(),
        Err(error) => {
            eprintln!("[sonder] microphone enumeration failed: {error}");
            Vec::new()
        }
    }
}

pub fn demo_microphone(slot: Arc<AudioSlot>, stop: Arc<AtomicBool>) {
    synthetic::spawn_audio_demo(slot, stop);
}
