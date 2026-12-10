//! Objects in space: what kinds there are, and what each is like.


/// What an object is.
#[derive(Clone, Copy, PartialEq, Eq, Debug, serde::Serialize, serde::Deserialize)]
pub enum ObjKind {
    /// a camera on a small bus, looking down at what it orbits
    Surveillance,
    /// a big dish on a truss, talking to the other systems
    Relay,
    /// a long tube, a telescope turned on what goes on below
    Telescope,
}

impl ObjKind {
    pub fn name(self) -> &'static str {
        match self {
            ObjKind::Surveillance => "surveillance satellite",
            ObjKind::Relay => "long-distance communication array",
            ObjKind::Telescope => "spy telescope",
        }
    }

    pub fn prefix(self) -> &'static str {
        match self {
            ObjKind::Surveillance => "SURV",
            ObjKind::Relay => "LDCA",
            ObjKind::Telescope => "SPYT",
        }
    }

    /// how big it is across, m (the target view, the hit radius)
    pub fn size(self) -> f32 {
        match self {
            ObjKind::Surveillance => 12.0,
            ObjKind::Relay => 30.0,
            ObjKind::Telescope => 20.0,
        }
    }

    /// how much a hit takes off it, against a ship's hull: the bigger,
    /// the sturdier
    pub fn strength(self) -> f32 {
        match self {
            ObjKind::Surveillance => 40.0,
            ObjKind::Relay => 110.0,
            ObjKind::Telescope => 75.0,
        }
    }

}
