//! Runs the voice model: phoneme numbers in, sound samples out, in small chunks.

use crate::text::{parts, Part, Pauses, Piece, Pronouncer};
use rten::{op_registry, Model, ModelOptions, NodeId, RunOptions, ThreadPool, Value, ValueOrView};
use rten_tensor::prelude::*;
use rten_tensor::{NdTensor, Tensor};
use std::sync::Arc;

pub const SAMPLE_RATE: u32 = 24_000;
pub const MIN_SPEED: f32 = 0.5;
pub const MAX_SPEED: f32 = 2.0;

/// Phonemes the model sees beyond the ones it speaks.
const LOOKAHEAD: usize = 2;
const FIRST_CHUNK: usize = 2;
const CHUNK_GROWTH: usize = 8;

/// Made from `voice-model.onnx` by `tools/convert_model.py`, which also prints
/// the two offsets below.
static MODEL: &[u8] = include_bytes!("../assets/voice-model-rten.onnx");
/// Byte offset of `pred.dur_head.2.bias` in the model file: log duration.
const DURATION_BIAS: usize = 274_989;
/// Byte offset of `pred.out_head.bias` (88 floats) in the model file.
const OUTPUT_BIAS: usize = 290_272;
const WHISPER_SPEED: f32 = 0.9;
/// Whisper comes out about 8 dB quieter than the normal voice.
const WHISPER_GAIN: f32 = 2.5;

/// The voices the owner picked by ear.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Voice {
    #[default]
    Fenrir,
    Bella,
    Adam,
    Michael,
    Heart,
}

impl Voice {
    /// In the order they are shown.
    pub const ALL: [Voice; 5] = [
        Voice::Fenrir,
        Voice::Bella,
        Voice::Adam,
        Voice::Michael,
        Voice::Heart,
    ];

    /// The name in the settings file and on the command line.
    pub fn key(self) -> &'static str {
        match self {
            Voice::Fenrir => "fenrir",
            Voice::Bella => "bella",
            Voice::Adam => "adam",
            Voice::Michael => "michael",
            Voice::Heart => "heart",
        }
    }

    pub fn from_key(key: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|v| v.key() == key)
    }

    fn vector(self) -> Vec<f32> {
        let bytes: &[u8] = match self {
            Voice::Fenrir => include_bytes!("../assets/fenrir.bin"),
            Voice::Bella => include_bytes!("../assets/bella.bin"),
            Voice::Adam => include_bytes!("../assets/adam.bin"),
            Voice::Michael => include_bytes!("../assets/michael.bin"),
            Voice::Heart => include_bytes!("../assets/heart.bin"),
        };
        bytes
            .chunks_exact(4)
            .map(|b| f32::from_le_bytes([b[0], b[1], b[2], b[3]]))
            .collect()
    }
}

/// The settings that change the model itself.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Style {
    pub whisper: bool,
    pub speed: f32,
}

impl Default for Style {
    fn default() -> Self {
        Self {
            whisper: false,
            speed: 1.0,
        }
    }
}

/// The model file with the bias values for `style` written into it.
fn styled_model(style: Style) -> Vec<u8> {
    let mut bytes = MODEL.to_vec();
    let mut add = |offset: usize, change: f32| {
        let slot = &mut bytes[offset..offset + 4];
        let value = f32::from_le_bytes([slot[0], slot[1], slot[2], slot[3]]) + change;
        slot.copy_from_slice(&value.to_le_bytes());
    };
    let mut speed = style.speed.clamp(MIN_SPEED, MAX_SPEED);
    if style.whisper {
        speed *= WHISPER_SPEED;
        add(OUTPUT_BIAS + 4, -30.0);
        for i in 50..55 {
            add(OUTPUT_BIAS + 4 * i, 8.0);
        }
        add(OUTPUT_BIAS + 4 * 87, -0.5);
    }
    if speed != 1.0 {
        add(DURATION_BIAS, -speed.ln());
    }
    bytes
}

/// A state tensor: its input, the output that replaces it, and its first value.
struct State {
    input: NodeId,
    output: NodeId,
    start: Value,
}

pub struct Engine {
    model: Model,
    style: Style,
    pronouncer: Pronouncer,
    phonemes: NodeId,
    voice: NodeId,
    commit: NodeId,
    audio: NodeId,
    states: Vec<State>,
    options: RunOptions,
}

fn load_model(style: Style) -> Result<Model, String> {
    let ops = op_registry!(
        Add, And, Cast, Clip, Concat, ConstantOfShape, Conv, Cos, CumSum, Div,
        DynamicQuantizeLinear, Equal, Erf, Exp, Expand, Floor, Gather, Greater, GreaterOrEqual, If,
        LayerNormalization, LessOrEqual, Log, MatMul, Mod, Mul, Neg, Pad, Pow,
        Range, Reciprocal, ReduceMean, ReduceSum, Reshape, Round, Shape, Sigmoid, Sin, Slice,
        Softmax, Sqrt, Squeeze, Sub, Tanh, Transpose, Unsqueeze, Where
    );
    ModelOptions::with_ops(ops)
        .prepack_weights(true)
        .load(styled_model(style))
        .map_err(|e| format!("cannot load the voice model: {e}"))
}

impl Engine {
    pub fn new(style: Style) -> Result<Self, String> {
        let model = load_model(style)?;
        let node = |name: &str| model.node_id(name).map_err(|e| e.to_string());
        let mut states = Vec::new();
        for (name, shape) in [
            ("enc_kv", &[4, 2, 1, 4, 60, 24][..]),
            ("dec_kv", &[4, 2, 1, 4, 122, 40]),
            ("stem_buf", &[1, 88, 3]),
            ("conv_buf", &[1, 120, 90]),
            ("phase_state", &[1]),
            ("ola_tail", &[1, 212]),
        ] {
            states.push(State {
                input: node(name)?,
                output: node(&format!("new_{name}"))?,
                start: Tensor::<f32>::zeros(shape).into(),
            });
        }
        for name in ["enc_pos", "dec_pos", "noise_pos"] {
            states.push(State {
                input: node(name)?,
                output: node(&format!("new_{name}"))?,
                start: Tensor::<i32>::zeros(&[1]).into(),
            });
        }
        let pool = Arc::new(ThreadPool::with_num_threads(1));
        Ok(Self {
            phonemes: node("phoneme_chunk")?,
            voice: node("voice_vec")?,
            commit: node("commit_len")?,
            audio: node("audio_chunk")?,
            states,
            style,
            pronouncer: Pronouncer::new()?,
            options: RunOptions::default().with_thread_pool(Some(pool)),
            model,
        })
    }

    /// Switches style. Node numbers stay the same: only weight values differ.
    pub fn set_style(&mut self, style: Style) -> Result<(), String> {
        if style != self.style {
            self.model = load_model(style)?;
            self.style = style;
        }
        Ok(())
    }

    /// Reads `text` aloud. `sink` gets each piece of sound as soon as it is made
    /// and returns false to stop early. Text without any words gives no sound.
    pub fn speak(
        &self,
        text: &str,
        voice: Voice,
        pauses: Pauses,
        sink: &mut dyn FnMut(&[f32]) -> bool,
    ) -> Result<(), String> {
        self.speak_parts(&parts(text, pauses), voice, &mut |_, sound| sink(sound))
    }

    /// As [`Engine::speak`]; `sink` also gets the part that the sound belongs to.
    pub fn speak_parts(
        &self,
        parts: &[Part],
        voice: Voice,
        sink: &mut dyn FnMut(&Part, &[f32]) -> bool,
    ) -> Result<(), String> {
        let voice = NdTensor::from_data([1, 224], voice.vector());
        if !parts.iter().any(|p| matches!(p.piece, Piece::Speech(_))) {
            return Ok(());
        }
        for part in parts {
            let goes_on = match &part.piece {
                Piece::Speech(sentence) => {
                    let ids = self.pronouncer.ids(sentence);
                    self.speak_ids(&ids, &voice, &mut |sound| sink(part, sound))?
                }
                Piece::Pause(ms) => {
                    let samples = *ms as usize * SAMPLE_RATE as usize / 1000;
                    sink(part, &vec![0.0; samples])
                }
            };
            if !goes_on {
                break;
            }
        }
        Ok(())
    }

    fn speak_ids(
        &self,
        ids: &[i32],
        voice: &NdTensor<f32, 2>,
        sink: &mut dyn FnMut(&[f32]) -> bool,
    ) -> Result<bool, String> {
        let mut state: Vec<Value> = self.states.iter().map(|s| s.start.clone()).collect();
        let mut outputs = vec![self.audio];
        outputs.extend(self.states.iter().map(|s| s.output));
        let mut pos = 0;
        let mut chunk = FIRST_CHUNK;
        while pos < ids.len() {
            let take = chunk.min(ids.len() - pos);
            let seen = &ids[pos..(pos + take + LOOKAHEAD).min(ids.len())];
            let phonemes = NdTensor::from_data([1, seen.len()], seen.to_vec());
            let commit = NdTensor::from_data([1], vec![take as i32]);
            let mut inputs: Vec<(NodeId, ValueOrView)> = vec![
                (self.phonemes, phonemes.into()),
                (self.voice, voice.view().into()),
                (self.commit, commit.into()),
            ];
            for (s, value) in self.states.iter().zip(state.drain(..)) {
                inputs.push((s.input, value.into()));
            }
            let mut results = self
                .model
                .run(inputs, &outputs, Some(self.options.clone()))
                .map_err(|e| format!("the voice model failed: {e}"))?
                .into_iter();
            let audio: Tensor<f32> = results
                .next()
                .and_then(|v| v.try_into().ok())
                .ok_or("the voice model gave no sound")?;
            state.extend(results);
            let mut samples = audio.to_vec();
            if self.style.whisper {
                samples.iter_mut().for_each(|s| *s *= WHISPER_GAIN);
            }
            if !sink(&samples) {
                return Ok(false);
            }
            pos += take;
            chunk += CHUNK_GROWTH;
        }
        Ok(true)
    }

    /// The whole text as one piece of sound.
    pub fn render(&self, text: &str, voice: Voice) -> Result<Vec<f32>, String> {
        let mut all = Vec::new();
        self.speak(text, voice, Pauses::default(), &mut |s| {
            all.extend_from_slice(s);
            true
        })?;
        Ok(all)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn float_at(bytes: &[u8], offset: usize) -> f32 {
        f32::from_le_bytes(bytes[offset..offset + 4].try_into().unwrap())
    }

    /// The offsets are only right for this exact file.
    #[test]
    fn model_file_has_the_expected_values_at_the_offsets() {
        assert_eq!(float_at(MODEL, DURATION_BIAS), 1.081_388_4);
        assert_eq!(float_at(MODEL, OUTPUT_BIAS), 0.004_011_98);
        assert_eq!(float_at(MODEL, OUTPUT_BIAS + 4), 0.167_039_33);
    }

    #[test]
    fn styles_change_only_the_intended_floats() {
        assert_eq!(styled_model(Style::default()), MODEL);
        let whisper = styled_model(Style {
            whisper: true,
            speed: 1.0,
        });
        let mut changed: Vec<usize> = (0..MODEL.len())
            .filter(|&i| MODEL[i] != whisper[i])
            .map(|i| {
                if (DURATION_BIAS..DURATION_BIAS + 4).contains(&i) {
                    usize::MAX
                } else {
                    (i - OUTPUT_BIAS) / 4
                }
            })
            .collect();
        changed.sort_unstable();
        changed.dedup();
        assert_eq!(changed, [1, 50, 51, 52, 53, 54, 87, usize::MAX]);
    }
}
