use super::*;

#[cfg(feature = "metrics")]
#[derive(Default)]
pub struct Counter(usize);

#[cfg(not(feature = "metrics"))]
#[derive(Default)]
pub struct Counter(());

impl Counter {
    #[cfg(feature = "metrics")]
    #[inline(always)]
    pub fn reset(&mut self) {
        self.0 = 0;
    }

    #[cfg(not(feature = "metrics"))]
    #[inline(always)]
    pub fn reset(&mut self) {}

    #[cfg(feature = "metrics")]
    #[inline(always)]
    pub fn count(&mut self, x: usize) {
        self.0 += x;
    }

    #[cfg(not(feature = "metrics"))]
    #[inline(always)]
    pub fn count(&mut self, _: usize) {}
}

#[derive(Default)]
pub struct Metrics {
    pub pixels_tested: Counter,
    pub pixels_drawn: Counter,
    pub polygons_drawn: Counter,
}

impl Metrics {
    pub fn new_frame(&mut self) {
        self.pixels_tested.reset();
        self.pixels_drawn.reset();
        self.polygons_drawn.reset();
    }

    #[cfg(not(feature = "metrics"))]
    pub fn display(&self, _: &mut impl Write) {}

    #[cfg(feature = "metrics")]
    pub fn display(&self, w: &mut impl Write) {
        writeln!(w, "Pixels tested: {}", self.pixels_tested.0).unwrap();
        writeln!(w, "Pixels drawn: {}", self.pixels_drawn.0).unwrap();
        writeln!(w, "Polygons drawn: {}", self.polygons_drawn.0).unwrap();
    }
}
