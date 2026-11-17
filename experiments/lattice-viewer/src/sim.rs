use lattice_bench::{Capsule, Dot, Params, lattice, step_rayon};
pub struct Simulation {
    pub dots: Vec<Dot>,
    pub spacing: f32,
    pub params: Params,
    pub time: f32,
}
impl Simulation {
    pub fn new(spacing: f32) -> Self {
        Self {
            dots: lattice(spacing),
            spacing,
            params: Params {
                sensitivity: 18.0,
                stiffness: 12.0,
                damping: 5.0,
                restitution: 0.65,
                ..Default::default()
            },
            time: 0.0,
        }
    }
    pub fn rebuild(&mut self, spacing: f32) {
        self.spacing = spacing;
        self.dots = lattice(spacing);
        self.time = 0.0;
    }
    pub fn reset(&mut self) {
        self.rebuild(self.spacing);
    }
    pub fn step(&mut self, caps: &[Capsule]) {
        step_rayon(&mut self.dots, caps, self.params);
        self.time += self.params.dt;
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn rebuild_counts() {
        let mut s = Simulation::new(0.2);
        assert_eq!(s.dots.len(), 31usize.pow(3));
        s.rebuild(0.1);
        assert_eq!(s.dots.len(), 61usize.pow(3));
        s.rebuild(0.075);
        assert_eq!(s.dots.len(), 81usize.pow(3));
        s.rebuild(0.05);
        assert_eq!(s.dots.len(), 121usize.pow(3));
    }
}
