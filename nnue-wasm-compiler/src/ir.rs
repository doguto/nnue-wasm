use std::array::from_fn;

pub type Vector = [u8; 16];

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Value(usize);

#[derive(Clone, Copy, Debug)]
pub enum Inst {
    Splat8(i8),
    Splat16(i16),
    NarrowI16S(Value, Value),
    NarrowI16U(Value, Value),
    NarrowI32S(Value, Value),
    NarrowI32U(Value, Value),
    MinS16(Value, Value),
    MaxS16(Value, Value),
    MaxS8(Value, Value),
    Add8(Value, Value),
    Add16(Value, Value),
    Mul16(Value, Value),
    ShrU16(Value, u32),
    ShrS16(Value, u32),
    Shl16(Value, u32),
    ShrU32(Value, u32),
    And(Value, Value),
    AndNot(Value, Value),
    Or(Value, Value),
    ExtMulLowU8(Value, Value),
    ExtMulHighU8(Value, Value),
    ExtMulLowS8(Value, Value),
    ExtMulHighS8(Value, Value),
    ExtMulLowS16(Value, Value),
    ExtMulHighS16(Value, Value),
    OddBytes(Value, Value),
    RelaxedDot16(Value, Value),
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Cpu {
    #[default]
    Both,
    X64,
    Arm64,
}

macro_rules! lanes {
    ($name:ident, $make:ident, $t:ty, $n:expr) => {
        fn $name(v: Vector) -> [$t; $n] {
            const SIZE: usize = 16 / $n;
            from_fn(|i| <$t>::from_le_bytes(from_fn(|b| v[i * SIZE + b])))
        }
        #[allow(clippy::modulo_one)]
        fn $make(f: impl Fn(usize) -> $t) -> Vector {
            const SIZE: usize = 16 / $n;
            from_fn(|i| f(i / SIZE).to_le_bytes()[i % SIZE])
        }
    };
}
lanes!(i8s, make_i8, i8, 16);
lanes!(i16s, make_i16, i16, 8);
lanes!(u16s, make_u16, u16, 8);
lanes!(i32s, make_i32, i32, 4);
lanes!(u32s, make_u32, u32, 4);

impl Inst {
    // V8's machine instruction counts, with AVX on x64. Constants are hoisted out of loops.
    fn cost(&self, cpu: Cpu) -> u32 {
        use Inst::*;
        let (x64, arm64) = match self {
            Splat8(_) | Splat16(_) => (0, 0),
            NarrowI16S(..) | NarrowI16U(..) | NarrowI32S(..) | NarrowI32U(..) => (1, 2),
            ExtMulLowU8(..) | ExtMulLowS8(..) | ExtMulLowS16(..) | ExtMulHighS16(..) => (3, 1),
            ExtMulHighU8(..) | ExtMulHighS8(..) => (4, 1),
            OddBytes(..) => (6, 1),
            // One instruction on x64, but measured to be slower than that.
            RelaxedDot16(..) => (2, 3),
            MinS16(..) | MaxS16(..) | MaxS8(..) | Add8(..) | Add16(..) | Mul16(..) | ShrU16(..) | ShrS16(..)
            | Shl16(..) | ShrU32(..) | And(..) | AndNot(..) | Or(..) => (1, 1),
        };
        match cpu {
            Cpu::Both => x64 + arm64,
            Cpu::X64 => x64,
            Cpu::Arm64 => arm64,
        }
    }

    // None when the result is not the same on every implementation.
    fn execute(&self, values: &[Vector]) -> Option<Vector> {
        use Inst::*;
        let v = |x: Value| values[x.0];
        let words = |x, y, f: &dyn Fn(i16, i16) -> i16| {
            let (a, b) = (i16s(v(x)), i16s(v(y)));
            make_i16(|i| f(a[i], b[i]))
        };
        let bytes = |x, y, f: &dyn Fn(u8, u8) -> u8| {
            let (a, b) = (v(x), v(y));
            from_fn(|i| f(a[i], b[i]))
        };
        let words_of = |x, y| {
            let (a, b) = (i16s(v(x)), i16s(v(y)));
            move |i: usize| if i < 8 { a[i] } else { b[i - 8] }
        };
        let doubles_of = |x, y| {
            let (a, b) = (i32s(v(x)), i32s(v(y)));
            move |i: usize| if i < 4 { a[i] } else { b[i - 4] }
        };
        let extmul_u8 = |x, y, from: usize| make_u16(|i| v(x)[from + i] as u16 * v(y)[from + i] as u16);
        let extmul_i8 = |x, y, from: usize| {
            let (a, b) = (i8s(v(x)), i8s(v(y)));
            make_i16(|i| a[from + i] as i16 * b[from + i] as i16)
        };
        let extmul_i16 = |x, y, from: usize| {
            let (a, b) = (i16s(v(x)), i16s(v(y)));
            make_i32(|i| a[from + i] as i32 * b[from + i] as i32)
        };
        Some(match *self {
            Splat8(c) => make_i8(|_| c),
            Splat16(c) => make_i16(|_| c),
            NarrowI16S(x, y) => make_i8(|i| words_of(x, y)(i).clamp(-128, 127) as i8),
            NarrowI16U(x, y) => from_fn(|i| words_of(x, y)(i).clamp(0, 255) as u8),
            NarrowI32S(x, y) => make_i16(|i| doubles_of(x, y)(i).clamp(-32768, 32767) as i16),
            NarrowI32U(x, y) => make_u16(|i| doubles_of(x, y)(i).clamp(0, 65535) as u16),
            MinS16(x, y) => words(x, y, &|a, b| a.min(b)),
            MaxS16(x, y) => words(x, y, &|a, b| a.max(b)),
            MaxS8(x, y) => bytes(x, y, &|a, b| (a as i8).max(b as i8) as u8),
            Add8(x, y) => bytes(x, y, &|a, b| a.wrapping_add(b)),
            Add16(x, y) => words(x, y, &|a, b| a.wrapping_add(b)),
            Mul16(x, y) => words(x, y, &|a, b| a.wrapping_mul(b)),
            ShrU16(x, n) => make_u16(|i| u16s(v(x))[i] >> n),
            ShrS16(x, n) => make_i16(|i| i16s(v(x))[i] >> n),
            Shl16(x, n) => make_u16(|i| u16s(v(x))[i] << n),
            ShrU32(x, n) => make_u32(|i| u32s(v(x))[i] >> n),
            And(x, y) => bytes(x, y, &|a, b| a & b),
            AndNot(x, y) => bytes(x, y, &|a, b| a & !b),
            Or(x, y) => bytes(x, y, &|a, b| a | b),
            ExtMulLowU8(x, y) => extmul_u8(x, y, 0),
            ExtMulHighU8(x, y) => extmul_u8(x, y, 8),
            ExtMulLowS8(x, y) => extmul_i8(x, y, 0),
            ExtMulHighS8(x, y) => extmul_i8(x, y, 8),
            ExtMulLowS16(x, y) => extmul_i16(x, y, 0),
            ExtMulHighS16(x, y) => extmul_i16(x, y, 4),
            OddBytes(x, y) => from_fn(|i| if i < 8 { v(x)[2 * i + 1] } else { v(y)[2 * i - 15] }),
            RelaxedDot16(x, y) => {
                let (a, b) = (i8s(v(x)), v(y));
                let sum = |i: usize| (0..2).map(|k| a[2 * i + k] as i32 * b[2 * i + k] as i32).sum::<i32>();
                if b.iter().any(|b| *b > 127) || (0..8).any(|i| i16::try_from(sum(i)).is_err()) {
                    return None;
                }
                make_i16(|i| sum(i) as i16)
            }
        })
    }

    fn print(&self, names: &[String]) -> String {
        use Inst::*;
        let call = |f: &str, x: &Value, y: &Value| format!("wasm_{f}({}, {})", names[x.0], names[y.0]);
        let shift = |f: &str, x: &Value, n: &u32| format!("wasm_{f}({}, {n})", names[x.0]);
        match self {
            Splat8(c) => format!("wasm_i8x16_const_splat({c})"),
            Splat16(c) => format!("wasm_i16x8_const_splat({c})"),
            NarrowI16S(x, y) => call("i8x16_narrow_i16x8", x, y),
            NarrowI16U(x, y) => call("u8x16_narrow_i16x8", x, y),
            NarrowI32S(x, y) => call("i16x8_narrow_i32x4", x, y),
            NarrowI32U(x, y) => call("u16x8_narrow_i32x4", x, y),
            MinS16(x, y) => call("i16x8_min", x, y),
            MaxS16(x, y) => call("i16x8_max", x, y),
            MaxS8(x, y) => call("i8x16_max", x, y),
            Add8(x, y) => call("i8x16_add", x, y),
            Add16(x, y) => call("i16x8_add", x, y),
            Mul16(x, y) => call("i16x8_mul", x, y),
            ShrU16(x, n) => shift("u16x8_shr", x, n),
            ShrS16(x, n) => shift("i16x8_shr", x, n),
            Shl16(x, n) => shift("i16x8_shl", x, n),
            ShrU32(x, n) => shift("u32x4_shr", x, n),
            And(x, y) => call("v128_and", x, y),
            AndNot(x, y) => call("v128_andnot", x, y),
            Or(x, y) => call("v128_or", x, y),
            ExtMulLowU8(x, y) => call("u16x8_extmul_low_u8x16", x, y),
            ExtMulHighU8(x, y) => call("u16x8_extmul_high_u8x16", x, y),
            ExtMulLowS8(x, y) => call("i16x8_extmul_low_i8x16", x, y),
            ExtMulHighS8(x, y) => call("i16x8_extmul_high_i8x16", x, y),
            ExtMulLowS16(x, y) => call("i32x4_extmul_low_i16x8", x, y),
            ExtMulHighS16(x, y) => call("i32x4_extmul_high_i16x8", x, y),
            OddBytes(x, y) => format!(
                "wasm_i8x16_shuffle({}, {}, 1, 3, 5, 7, 9, 11, 13, 15, 17, 19, 21, 23, 25, 27, 29, 31)",
                names[x.0], names[y.0]
            ),
            RelaxedDot16(x, y) => call("i16x8_relaxed_dot_i8x16_i7x16", x, y),
        }
    }
}

// Straight-line SSA over v128. The first `inputs` values are the arguments.
#[derive(Clone, Debug)]
pub struct Kernel {
    pub name: &'static str,
    inputs: usize,
    insts: Vec<Inst>,
    output: Value,
}

pub struct Builder {
    inputs: usize,
    insts: Vec<Inst>,
}

impl Builder {
    pub fn add(&mut self, inst: Inst) -> Value {
        self.insts.push(inst);
        Value(self.inputs + self.insts.len() - 1)
    }
}

impl Kernel {
    pub fn build<const N: usize>(name: &'static str, body: impl FnOnce(&mut Builder, [Value; N]) -> Value) -> Kernel {
        let mut builder = Builder { inputs: N, insts: Vec::new() };
        let output = body(&mut builder, from_fn(Value));
        Kernel { name, inputs: N, insts: builder.insts, output }
    }

    pub fn cost(&self, cpu: Cpu) -> u32 {
        self.insts.iter().map(|i| i.cost(cpu)).sum()
    }

    pub fn uses_relaxed(&self) -> bool {
        self.insts.iter().any(|i| matches!(i, Inst::RelaxedDot16(..)))
    }

    pub fn run(&self, arguments: &[Vector]) -> Option<Vector> {
        assert_eq!(arguments.len(), self.inputs);
        let mut values = arguments.to_vec();
        for inst in &self.insts {
            values.push(inst.execute(&values)?);
        }
        Some(values[self.output.0])
    }

    // Appends C++ statements and returns the expression of the output.
    pub fn print(&self, arguments: &[String], prefix: &str, depth: usize, out: &mut String) -> String {
        let mut names = arguments.to_vec();
        for inst in &self.insts {
            let text = inst.print(&names);
            if matches!(inst, Inst::Splat8(_) | Inst::Splat16(_)) {
                names.push(text);
                continue;
            }
            let name = format!("{prefix}{}", names.len());
            *out += &format!("{}const v128_t {name} = {text};\n", "    ".repeat(depth));
            names.push(name);
        }
        names[self.output.0].clone()
    }
}
