use std::{
    fs,
    io::{self, BufRead, Write},
    path::PathBuf,
    time::Instant,
};
use tinyasr::{DEFAULT_BEAM, Models, Transcription};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let dir = PathBuf::from(
        std::env::args_os()
            .nth(1)
            .ok_or("Usage: voice-probe AUDIO_DIR")?,
    );
    let hints = std::env::args_os().any(|arg| arg == "--hints");
    let pad = std::env::args_os().any(|arg| arg == "--pad");
    let start = Instant::now();
    let mut models = Models::load_file("target/en-ru-uk.tzf", "target/silero_vad.onnx")?;
    models.set_threads(1);
    eprintln!("load_ms={:.1}", start.elapsed().as_secs_f64() * 1000.);
    for line in io::stdin().lock().lines() {
        let index: usize = line?.parse()?;
        let lang = include_str!("../phrases.tsv")
            .lines()
            .nth(index)
            .ok_or("unknown index")?
            .split('\t')
            .next()
            .unwrap();
        let bytes = fs::read(dir.join(format!("{index:02}.pcm")))?;
        if bytes.is_empty() || !bytes.len().is_multiple_of(2) {
            return Err("expected signed 16-bit mono PCM".into());
        }
        let samples: Vec<_> = bytes
            .as_chunks::<2>()
            .0
            .iter()
            .map(|v| i16::from_le_bytes(*v) as f32 / 32768.)
            .collect();
        let start = Instant::now();
        let mut decoder = Transcription::new(&models, lang, DEFAULT_BEAM)?;
        if hints {
            let phrases: Vec<_> = include_str!("../phrases.tsv")
                .lines()
                .filter_map(|row| {
                    let mut fields = row.split('\t');
                    (fields.next()? == lang && fields.next()? == "basic")
                        .then(|| fields.next().unwrap())
                })
                .collect();
            decoder.set_context_phrases(&phrases, tinyasr::DEFAULT_CONTEXT_SCORE);
        }
        if pad {
            decoder.push(&[0.0; 4000]); // 250 ms at 16 kHz, no sleep or microphone pre-roll
        }
        decoder.push(&samples);
        decoder.finish();
        let mut text = String::new();
        for word in decoder.flatten() {
            if !word.join && !text.is_empty() {
                text.push(' ');
            }
            text.push_str(&word.text);
        }
        println!("{:.3}\t{}", start.elapsed().as_secs_f64() * 1000., text);
        io::stdout().flush()?;
    }
    Ok(())
}
