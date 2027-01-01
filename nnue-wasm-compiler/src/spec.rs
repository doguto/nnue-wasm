#[derive(Clone, Copy, Debug, PartialEq)]
pub enum LayerKind {
    PairwiseMul { clamp: i32, shift: u32 },
    Clip { shift: u32 },
    FirstSqrClip { clamp: i32, shift: u32 },
    SqrClip { shift: u32 },
    SqrConcatClip { shift: u32 },
    // With a shortcut, the last output skips the following layers and is added to the score.
    Affine { shortcut: bool },
}

#[derive(Clone, Debug)]
pub struct Layer {
    pub kind: LayerKind,
    pub inputs: usize,
    pub outputs: usize,
}

impl Layer {
    pub fn is_affine(&self) -> bool {
        matches!(self.kind, LayerKind::Affine { .. })
    }
}

#[derive(Clone, Debug, Default)]
pub struct Spec {
    pub name: String,
    pub features: usize,
    pub active: usize,
    pub width: usize,
    pub stacks: usize,
    pub layers: Vec<Layer>,
}

impl Spec {
    pub fn affines(&self) -> impl Iterator<Item = (usize, &Layer)> {
        self.layers.iter().enumerate().filter(|(_, l)| l.is_affine())
    }

    pub fn has_shortcut(&self) -> bool {
        self.layers.iter().any(|l| l.kind == LayerKind::Affine { shortcut: true })
    }

    pub fn parse(text: &str) -> Result<Spec, String> {
        let mut spec = Spec { stacks: 1, ..Spec::default() };
        let mut units = 0;
        for (index, line) in text.lines().enumerate() {
            spec.parse_line(line, &mut units).map_err(|why| format!("{}: {why}", index + 1))?;
        }
        let complete = !spec.name.is_empty() && spec.features > 0 && spec.active > 0 && spec.stacks > 0;
        let ends_in_score = spec.layers.last().is_some_and(|l| l.is_affine() && l.outputs == 1);
        if !complete || !ends_in_score {
            return Err(" a network needs a name, features, active, and a final 'affine 1'".into());
        }
        Ok(spec)
    }

    fn parse_line(&mut self, line: &str, units: &mut usize) -> Result<(), String> {
        let mut words = line.split('#').next().unwrap_or("").split_whitespace();
        let Some(keyword) = words.next() else { return Ok(()) };

        match keyword {
            "network" => {
                self.name = words.next().ok_or("expected a name")?.into();
                return finish(words);
            }
            "features" => {
                self.features = integer(words.next(), "feature count")? as usize;
                let [active] = options(words, ["active"], [self.active as u32])?;
                self.active = active as usize;
                return Ok(());
            }
            "transformer" => {
                self.width = integer(words.next(), "width")? as usize;
                if self.width == 0 || !self.width.is_multiple_of(128) {
                    return Err("the width must be a multiple of 128".into());
                }
                *units = self.width;
                return finish(words);
            }
            "stacks" => {
                self.stacks = integer(words.next(), "stack count")? as usize;
                return finish(words);
            }
            _ if self.width == 0 => return Err("'transformer' must come first".into()),
            _ => {}
        }

        let first = self.layers.is_empty();
        let layer = match keyword {
            "pairwise_mul" => {
                if !first {
                    return Err("pairwise_mul must follow the transformer".into());
                }
                let (clamp, shift) = product(words)?;
                Layer { kind: LayerKind::PairwiseMul { clamp, shift }, inputs: 2 * *units, outputs: *units }
            }
            "clip" => {
                let [shift] = options(words, ["shift"], [0])?;
                check_shift(shift, 15)?;
                let size = if first { 2 * *units } else { *units };
                Layer { kind: LayerKind::Clip { shift }, inputs: size, outputs: size }
            }
            "sqr_clip" if first => {
                let (clamp, shift) = product(words)?;
                let size = 2 * *units;
                Layer { kind: LayerKind::FirstSqrClip { clamp, shift }, inputs: size, outputs: size }
            }
            "sqr_clip" => {
                let [shift] = options(words, ["shift"], [0])?;
                check_shift(shift, 15)?;
                Layer { kind: LayerKind::SqrClip { shift }, inputs: *units, outputs: *units }
            }
            "sqr_concat_clip" => {
                if first {
                    return Err("sqr_concat_clip cannot follow the transformer".into());
                }
                let [shift] = options(words, ["shift"], [0])?;
                check_shift(shift, 12)?;
                Layer { kind: LayerKind::SqrConcatClip { shift }, inputs: *units, outputs: 2 * *units }
            }
            "affine" => {
                let outputs = integer(words.next(), "output count")? as usize;
                let shortcut = match words.next() {
                    None => false,
                    Some("shortcut") if self.layers.len() == 1 && outputs > 1 => true,
                    Some("shortcut") => return Err("only the first affine layer can have a shortcut".into()),
                    Some(word) => return Err(format!("unexpected '{word}'")),
                };
                finish(words)?;
                if outputs != 1 && (outputs == 0 || !outputs.is_multiple_of(8)) {
                    return Err("affine outputs must be 1 or a multiple of 8".into());
                }
                Layer { kind: LayerKind::Affine { shortcut }, inputs: *units, outputs }
            }
            _ => return Err(format!("unknown keyword '{keyword}'")),
        };
        if (self.layers.len() % 2 == 1) != layer.is_affine() {
            return Err("activations and affine layers must alternate".into());
        }
        *units = layer.outputs - (layer.kind == LayerKind::Affine { shortcut: true }) as usize;
        self.layers.push(layer);
        Ok(())
    }
}

fn integer(word: Option<&str>, what: &str) -> Result<u32, String> {
    let value: u32 = word.and_then(|w| w.parse().ok()).ok_or_else(|| format!("expected {what}"))?;
    if value > 1 << 24 {
        return Err(format!("{what} is too large"));
    }
    Ok(value)
}

fn product<'a>(words: impl Iterator<Item = &'a str>) -> Result<(i32, u32), String> {
    let [clamp, shift] = options(words, ["clamp", "shift"], [127, 0])?;
    if shift > 15 || clamp > 255 || (clamp * clamp) >> shift > 127 {
        return Err("the products must fit in 7 bits after the shift".into());
    }
    Ok((clamp as i32, shift))
}

fn check_shift(shift: u32, max: u32) -> Result<(), String> {
    if shift > max {
        Err(format!("shift must be at most {max}"))
    } else {
        Ok(())
    }
}

fn finish<'a>(mut words: impl Iterator<Item = &'a str>) -> Result<(), String> {
    words.next().map_or(Ok(()), |w| Err(format!("unexpected '{w}'")))
}

fn options<'a, const N: usize>(
    mut words: impl Iterator<Item = &'a str>,
    names: [&str; N],
    mut values: [u32; N],
) -> Result<[u32; N], String> {
    while let Some(name) = words.next() {
        let index = names.iter().position(|n| *n == name).ok_or_else(|| format!("unknown option '{name}'"))?;
        values[index] = integer(words.next(), name)?;
    }
    Ok(values)
}

#[cfg(test)]
mod tests {
    use super::*;

    const KA2: &str = include_str!("../specs/ka2_2048_8_64.nnue");

    #[test]
    fn reads_the_layers() {
        let spec = Spec::parse(KA2).unwrap();
        assert_eq!((spec.features, spec.active, spec.width, spec.stacks), (1791, 40, 2048, 8));
        let shapes: Vec<_> = spec.affines().map(|(_, l)| (l.inputs, l.outputs)).collect();
        assert_eq!(shapes, [(2048, 8), (16, 64), (64, 1)]);
    }

    #[test]
    fn keeps_the_shortcut_out_of_the_next_layer() {
        let spec = Spec::parse(&KA2.replacen("affine 8", "affine 8 shortcut", 1)).unwrap();
        assert!(spec.has_shortcut());
        let shapes: Vec<_> = spec.affines().map(|(_, l)| (l.inputs, l.outputs)).collect();
        assert_eq!(shapes, [(2048, 8), (14, 64), (64, 1)]);
    }

    #[test]
    fn rejects_invalid_networks() {
        for (from, to, message) in [
            ("clamp 127 shift 7", "clamp 255 shift 8", "7 bits"),
            ("affine 64", "affine 60", "multiple of 8"),
            ("affine 1\n", "", "final 'affine 1'"),
            ("affine 64", "affine 64 shortcut", "only the first affine layer"),
            ("transformer 2048", "transformer 100", "multiple of 128"),
            ("clip shift 6\naffine 1\n", "affine 1\n", "alternate"),
            ("shift 6", "shfit 6", "unknown option"),
        ] {
            let error = Spec::parse(&KA2.replacen(from, to, 1)).unwrap_err();
            assert!(error.contains(message), "{error}");
        }
    }
}
