use crate::spec::Spec;

// The parts of nn.bin that decide how the kernels are generated.
pub struct Network {
    pub ft_biases: Vec<i16>,
    pub ft_weights: Vec<i16>, // [feature][unit]
}

struct Reader<'a>(&'a [u8]);

impl<'a> Reader<'a> {
    fn take(&mut self, size: usize) -> Option<&'a [u8]> {
        let (head, tail) = self.0.split_at_checked(size)?;
        self.0 = tail;
        Some(head)
    }

    fn u32(&mut self) -> Option<u32> {
        self.take(4).map(|b| u32::from_le_bytes(b.try_into().unwrap()))
    }

    fn i16s(&mut self, count: usize) -> Option<Vec<i16>> {
        const MAGIC: &[u8] = b"COMPRESSED_LEB128";
        if !self.0.starts_with(MAGIC) {
            let bytes = self.take(count * 2)?;
            return Some(bytes.as_chunks().0.iter().map(|b| i16::from_le_bytes(*b)).collect());
        }
        self.take(MAGIC.len())?;
        let size = self.u32()? as usize;
        let mut bytes = self.take(size)?.iter();
        let values = (0..count).map(|_| leb128(&mut bytes)).collect::<Option<Vec<_>>>()?;
        bytes.next().is_none().then_some(values)
    }
}

fn leb128<'a>(bytes: &mut impl Iterator<Item = &'a u8>) -> Option<i16> {
    let mut value = 0i32;
    for shift in [0, 7, 14] {
        let byte = *bytes.next()? as i32;
        value |= (byte & 0x7f) << shift;
        if byte & 0x80 == 0 {
            if byte & 0x40 != 0 {
                value |= -(1 << (shift + 7));
            }
            return value.try_into().ok();
        }
    }
    None
}

impl Network {
    pub fn parse(data: &[u8], spec: &Spec) -> Result<Network, &'static str> {
        let mut r = Reader(data);
        let mut header = || {
            r.take(8)?;
            let length = r.u32()? as usize;
            r.take(length)
        };
        header().ok_or("truncated header")?;

        let mut transformer = || {
            r.take(4)?;
            Some(Network { ft_biases: r.i16s(spec.width)?, ft_weights: r.i16s(spec.width * spec.features)? })
        };
        let network = transformer().ok_or("invalid feature transformer")?;

        let stack_size = |(_, l): (usize, &crate::spec::Layer)| l.outputs * (4 + l.inputs.next_multiple_of(32));
        let expected = spec.stacks * (4 + spec.affines().map(stack_size).sum::<usize>());
        match r.0.len() {
            n if n < expected => Err("truncated layer stack"),
            n if n > expected => Err("trailing data: the shape does not match the file"),
            _ => Ok(network),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decodes_leb128() {
        for (bytes, value) in [
            (&[0x00][..], Some(0)),
            (&[0x7f], Some(-1)),
            (&[0x3f], Some(63)),
            (&[0xc0, 0x00], Some(64)),
            (&[0x80, 0x7f], Some(-128)),
            (&[0xff, 0xff, 0x01], Some(32767)),
            (&[0x80, 0x80, 0x7e], Some(-32768)),
            (&[0x80, 0x80, 0x02], None),
            (&[0x80], None),
        ] {
            assert_eq!(leb128(&mut bytes.iter()), value, "{bytes:?}");
        }
    }
}
