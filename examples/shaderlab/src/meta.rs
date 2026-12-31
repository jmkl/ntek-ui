//! Slider declarations read from a shader's comments, so each shader names and ranges its own variables:
//!
//! ```wgsl
//! // @param 0 Strength 0.02 0.3 0.12     index, label, min, max, default (min / max / default are optional)
//! // @param 1 Speed
//! ```
//!
//! Without a declaration a slider is `u.params.x` (y, z, w) over 0..1.

/// One `u.params` slot as the studio shows it.
#[derive(Clone, Debug, PartialEq)]
pub struct Param {
    pub label: String,
    pub min: f32,
    pub max: f32,
    pub default: f32,
    /// declared by the shader (otherwise a placeholder)
    pub declared: bool,
}

impl Param {
    fn placeholder(i: usize) -> Param {
        Param {
            label: format!("u.params.{}", ["x", "y", "z", "w"][i]),
            min: 0.0,
            max: 1.0,
            default: 0.5,
            declared: false,
        }
    }

    /// Slider position (0..=1) of a value.
    pub fn norm(&self, v: f32) -> f32 {
        ((v - self.min) / (self.max - self.min)).clamp(0.0, 1.0)
    }

    /// Value at a slider position.
    pub fn at(&self, k: f32) -> f32 {
        self.min + k.clamp(0.0, 1.0) * (self.max - self.min)
    }
}

/// The four slots of `src`, with declarations from its `// @param` lines.
pub fn parse(src: &str) -> [Param; 4] {
    let mut out = [0, 1, 2, 3].map(Param::placeholder);
    for line in src.lines() {
        let Some(rest) = line
            .trim()
            .strip_prefix("//")
            .map(str::trim)
            .and_then(|l| l.strip_prefix("@param"))
        else {
            continue;
        };
        let mut words = rest.split_whitespace();
        let Some(i) = words
            .next()
            .and_then(|w| w.parse::<usize>().ok())
            .filter(|i| *i < 4)
        else {
            continue;
        };
        // label: words up to the first number; then up to three numbers
        let mut label = Vec::new();
        let mut nums = Vec::new();
        for w in words {
            match w.parse::<f32>() {
                Ok(n) if n.is_finite() => nums.push(n),
                _ if nums.is_empty() => label.push(w),
                _ => break,
            }
        }
        let mut p = Param::placeholder(i);
        if !label.is_empty() {
            p.label = label.join(" ");
        }
        p.declared = true;
        if nums.len() >= 2 && nums[0] < nums[1] {
            p.min = nums[0];
            p.max = nums[1];
            p.default = p.min;
        }
        if let Some(d) = nums.get(2) {
            p.default = d.clamp(p.min, p.max);
        }
        out[i] = p;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn declared_and_placeholder_slots() {
        let p = parse("// @param 0 Strength 0.02 0.3 0.12\n// @param 2 Two words\nfn effect() {}");
        assert_eq!(p[0].label, "Strength");
        assert_eq!((p[0].min, p[0].max, p[0].default), (0.02, 0.3, 0.12));
        assert!(p[0].declared);
        assert_eq!(p[2].label, "Two words");
        assert_eq!((p[2].min, p[2].max), (0.0, 1.0));
        assert_eq!(p[1].label, "u.params.y");
        assert!(!p[1].declared);
    }

    #[test]
    fn bad_declarations_are_ignored() {
        let p = parse(
            "// @param 9 Out\n// @param x Nope\n// @param 1 Backwards 5 1\n//@param 3 NoSpace 1 2",
        );
        assert!(!p[0].declared);
        assert_eq!((p[1].min, p[1].max), (0.0, 1.0)); // 5 > 1: range ignored, label kept
        assert_eq!(p[1].label, "Backwards");
        assert_eq!(p[3].label, "NoSpace");
    }

    #[test]
    fn default_is_clamped_and_values_map() {
        let p = parse("// @param 0 A 0 10 99");
        assert_eq!(p[0].default, 10.0);
        assert_eq!(p[0].norm(5.0), 0.5);
        assert_eq!(p[0].at(0.25), 2.5);
    }
}
