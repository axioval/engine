//! A line running straight from point to point, open or closed: the outline of
//! a footprint or the axis of a pipe, and where along it something lies (#636).

/// A point of a course; its height is zero where the course lies in plan.
type P3 = [f64; 3];

/// A course, and how far the true one may lie from it.
pub(crate) struct Course {
    points: Vec<P3>,
    /// How far along each point lies.
    places: Vec<f64>,
    pub(crate) closed: bool,
    pub(crate) off: f64,
}

/// Where along a course something known only within a distance lies.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Foot {
    pub(crate) station: (f64, f64),
    /// The point of the course nearest to it.
    pub(crate) at: P3,
    /// The direction of the course there, and from where to where along it the
    /// course keeps that direction.
    pub(crate) direction: P3,
    pub(crate) straight: (f64, f64),
}

fn less(a: P3, b: P3) -> P3 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

fn dot(a: P3, b: P3) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn norm(a: P3) -> f64 {
    dot(a, a).sqrt()
}

impl Course {
    /// The course through `points`, `None` for one without length. A closed
    /// one runs on from the last point to the first.
    pub(crate) fn new(mut points: Vec<P3>, closed: bool, off: f64) -> Option<Self> {
        if closed && let Some(&first) = points.first() {
            points.push(first);
        }
        points.dedup_by(|a, b| norm(less(*a, *b)) <= 0.0);
        let mut places = vec![0.0];
        for pair in points.windows(2) {
            places.push(places[places.len() - 1] + norm(less(pair[1], pair[0])));
        }
        (points.len() > 1).then_some(Self {
            points,
            places,
            closed,
            off,
        })
    }

    pub(crate) fn length(&self) -> f64 {
        self.places[self.places.len() - 1]
    }

    /// Where along the course the point `p`, known `within` a distance, has its
    /// foot. Every piece of the course that may hold the nearest point is taken
    /// into account: beside an inner corner two do, and the station then holds
    /// both.
    pub(crate) fn foot(&self, p: P3, within: f64) -> Foot {
        let within = within + self.off;
        let feet: Vec<(f64, f64, usize)> = self
            .points
            .windows(2)
            .enumerate()
            .map(|(index, pair)| {
                let along = less(pair[1], pair[0]);
                let length = norm(along);
                let to = (dot(less(p, pair[0]), along) / length).clamp(0.0, length);
                let at = [0, 1, 2].map(|axis| (to / length).mul_add(along[axis], pair[0][axis]));
                (norm(less(p, at)), to, index)
            })
            .collect();
        let nearest = feet
            .iter()
            .copied()
            .min_by(|a, b| a.0.total_cmp(&b.0))
            .unwrap_or((0.0, 0.0, 0));
        let whole = self.length();
        let station = self.places[nearest.2] + nearest.1;
        let (mut low, mut high) = (station, station);
        // Rounding tells two feet as near no better than this.
        let slack = 2.0 * within + 1.0e-12 * (1.0 + norm(p));
        for &(apart, to, index) in &feet {
            if apart > nearest.0 + slack {
                continue;
            }
            let (from, end) = (self.places[index], self.places[index + 1]);
            let mut held = [
                (from + to - within).max(from),
                (from + to + within).min(end),
            ];
            if self.closed {
                let round = ((station - f64::midpoint(held[0], held[1])) / whole).round() * whole;
                held = held.map(|at| at + round);
            }
            low = low.min(held[0]);
            high = high.max(held[1]);
        }
        let (a, b) = (self.points[nearest.2], self.points[nearest.2 + 1]);
        let along = less(b, a);
        let length = norm(along);
        let direction = along.map(|part| part / length);
        Foot {
            station: (low, high),
            at: [0, 1, 2].map(|axis| nearest.1.mul_add(direction[axis], a[axis])),
            direction,
            straight: self.straight(nearest.2),
        }
    }

    /// From where to where the course runs on as straight as its piece
    /// `index` does.
    fn straight(&self, index: usize) -> (f64, f64) {
        let turned = |a: usize, b: usize| {
            let (u, v) = (
                less(self.points[a + 1], self.points[a]),
                less(self.points[b + 1], self.points[b]),
            );
            dot(u, v) < norm(u) * norm(v) * (1.0 - 1.0e-12)
        };
        let mut from = index;
        while from > 0 && !turned(from - 1, index) {
            from -= 1;
        }
        let mut to = index;
        while to + 2 < self.points.len() && !turned(index, to + 1) {
            to += 1;
        }
        (self.places[from], self.places[to + 1])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn near(a: f64, b: f64) -> bool {
        (a - b).abs() < 1.0e-9
    }

    /// Round a house 10 m by 6 m.
    #[test]
    fn a_foot_is_found_round_an_outline_and_past_its_seam() {
        let house = Course::new(
            vec![
                [0.0, 0.0, 0.0],
                [4.0, 0.0, 0.0],
                [10.0, 0.0, 0.0],
                [10.0, 6.0, 0.0],
                [0.0, 6.0, 0.0],
            ],
            true,
            0.0,
        )
        .unwrap();
        assert!(near(house.length(), 32.0));
        let foot = house.foot([10.1, 2.0, 0.0], 0.0);
        assert!(near(foot.station.0, 12.0) && near(foot.station.1, 12.0));
        assert!(foot.straight == (10.0, 16.0) && near(foot.direction[1], 1.0));
        // Beyond an outer corner the corner is nearest; both pieces hold it.
        let corner = house.foot([10.2, -0.2, 0.0], 0.0);
        assert!(near(corner.station.0, 10.0) && near(corner.station.1, 10.0));
        // As near to two walls as to one another: either may hold it.
        let inside = house.foot([9.0, 1.0, 0.0], 0.0);
        assert!(near(inside.station.0, 9.0) && near(inside.station.1, 11.0));
        // At the seam the end of the ring is no other place than its start.
        let seam = house.foot([0.0, 0.0, 0.0], 0.01);
        assert!(seam.station.1 - seam.station.0 <= 0.021, "{seam:?}");
        // A point drawn into a wall is no corner.
        assert_eq!(house.foot([5.0, 0.0, 0.0], 0.0).straight, (0.0, 10.0));
    }
}
