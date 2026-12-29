use super::*;
#[derive(Default, PartialEq)]
pub(super) struct Node<'a> {
    pub(super) values: Vec<&'a str>,
    pub(super) children: Vec<Node<'a>>,
}

pub(super) fn bad() -> AiRoomError {
    invalid("Invalid KiCad expression or coordinate")
}

impl<'a> Node<'a> {
    pub(super) fn val(&self, i: usize) -> &'a str {
        self.values.get(i).copied().unwrap_or("")
    }
    pub(super) fn tag(&self) -> &'a str {
        self.val(0)
    }
    pub(super) fn get(&self, key: &str) -> Option<&Self> {
        self.children.iter().find(|c| c.tag() == key)
    }
    pub(super) fn field(&self, key: &str) -> &'a str {
        self.get(key).map_or("", |v| v.val(1))
    }
    pub(super) fn num(&self, i: usize) -> Result<f64> {
        self.val(i)
            .parse::<f64>()
            .ok()
            .filter(|n| n.abs() < 100000.)
            .ok_or_else(bad)
    }
    fn footprint_transform(&self) -> Result<Option<&Self>> {
        if self.tag() != "footprint" {
            return Ok(None);
        }
        let Some(t) = self.get("transform") else {
            return Ok(None);
        };
        if self.get("at").is_some()
            || t.children
                .iter()
                .any(|n| !matches!(n.tag(), "translate" | "rotate" | "scale"))
            || (t.get("scale").is_some() && t.xy("scale")? != [1., 1.])
        {
            return Err(invalid("Unsupported footprint transform"));
        }
        Ok(Some(t))
    }
    pub(super) fn xy(&self, key: &str) -> Result<[f64; 2]> {
        if key == "at" {
            if let Some(t) = self.footprint_transform()? {
                return t.xy("translate");
            }
        }
        let n = self.get(key).ok_or_else(bad)?;
        Ok([n.num(1)?, n.num(2)?])
    }
    pub(super) fn rotation(&self) -> Result<f64> {
        if let Some(t) = self.footprint_transform()? {
            return Ok(t
                .get("rotate")
                .map(|r| r.num(1))
                .transpose()?
                .unwrap_or(0.)
                .to_radians());
        }
        let at = self.get("at").ok_or_else(bad)?;
        if at.val(3).is_empty() {
            Ok(0.)
        } else {
            Ok(at.num(3)?.to_radians())
        }
    }
}

impl<'a> Node<'a> {
    pub(super) fn all<'b>(&'b self, key: &'b str) -> impl Iterator<Item = &'b Self> {
        self.children.iter().filter(move |c| c.tag() == key)
    }
    pub(super) fn prop(&self, key: &str) -> &'a str {
        self.all("property")
            .find(|n| n.val(1) == key)
            .map(|n| n.val(2))
            .unwrap_or("")
    }
    pub(super) fn parse(text: &'a str) -> Result<Self> {
        let mut stack = Vec::<Self>::new();
        let mut root = None;
        let mut end = 0;
        let mut budget = 450000;
        for m in project::TOKEN.find_iter(text) {
            if root.is_some() || !text[end..m.start()].trim().is_empty() {
                return Err(bad());
            }
            end = m.end();
            match m.as_str() {
                "(" if stack.len() < 96 && budget > 0 => {
                    budget -= 1;
                    stack.push(Self::default())
                }
                "(" => return Err(bad()),
                ")" => {
                    let n = stack.pop().ok_or_else(bad)?;
                    if n.tag().is_empty() {
                        return Err(bad());
                    }
                    if let Some(p) = stack.last_mut() {
                        p.children.push(n)
                    } else {
                        root = Some(n)
                    }
                }
                value => {
                    let n = stack.last_mut().ok_or_else(bad)?;
                    if n.values.len() < 32 {
                        n.values.push(value.trim_matches('"'))
                    }
                }
            }
        }
        if !text[end..].trim().is_empty() {
            return Err(bad());
        }
        root.ok_or_else(bad)
    }
}
