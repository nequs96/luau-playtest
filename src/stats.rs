//! What many runs say, and how sure it is.

/// The value below which the share `q` of the values lies.
pub fn quantile(values: &[f64], q: f64) -> f64 {
    let mut sorted = values.to_vec();
    sorted.sort_by(f64::total_cmp);
    let at = q * (sorted.len().max(1) - 1) as f64;
    let (low, high) = (at.floor() as usize, at.ceil() as usize);
    match (sorted.get(low), sorted.get(high)) {
        (Some(a), Some(b)) => a + (b - a) * (at - at.floor()),
        _ => f64::NAN,
    }
}

pub fn mean(values: &[f64]) -> f64 {
    values.iter().sum::<f64>() / values.len() as f64
}

/// Standard deviation of the values around their mean; 0 for fewer than two.
pub fn spread(values: &[f64]) -> f64 {
    if values.len() < 2 {
        return 0.0;
    }
    let m = mean(values);
    (values.iter().map(|v| (v - m).powi(2)).sum::<f64>() / (values.len() - 1) as f64).sqrt()
}

/// The same seeds before and after a change. Runs with one seed share their luck, so their differences say more than two averages do.
#[derive(Debug, PartialEq)]
pub struct Paired {
    /// Mean of (after - before).
    pub change: f64,
    /// The true mean lies within `change` +- this in about 95 of 100 cases.
    pub margin: f64,
    /// Seeds after which a change of this size would be clear. None: there is no change to speak of.
    pub seeds_needed: Option<u64>,
}

impl Paired {
    pub fn of(before: &[f64], after: &[f64]) -> Paired {
        let differences: Vec<f64> = before.iter().zip(after).map(|(b, a)| a - b).collect();
        let n = differences.len() as f64;
        let (change, sd) = (mean(&differences), spread(&differences));
        let needed = (2.0 * sd / change).powi(2);
        Paired { change, margin: 2.0 * sd / n.sqrt(), seeds_needed: (change != 0.0 && needed.is_finite()).then_some((needed.ceil() as u64).max(8)) }
    }

    /// Too few seeds say nothing, however equal they are.
    pub fn is_clear(&self, seeds: usize) -> bool {
        seeds >= 8 && self.change != 0.0 && self.change.abs() > self.margin
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn quantiles_lie_between_the_values() {
        assert_eq!(quantile(&[3.0, 1.0, 2.0], 0.5), 2.0);
        assert_eq!(quantile(&[1.0, 2.0], 0.5), 1.5);
        assert_eq!(quantile(&[1.0, 2.0, 3.0, 4.0, 5.0], 0.25), 2.0);
        assert!(quantile(&[], 0.5).is_nan());
    }

    #[test]
    fn pairs_see_through_the_luck_of_the_seeds() {
        // Runs differ by tens, the change is 1 in each of them.
        let before: Vec<f64> = (0..10).map(|i| f64::from(i * 37 % 50)).collect();
        let after: Vec<f64> = before.iter().enumerate().map(|(i, v)| v + 1.0 + f64::from(i as u8 % 2) * 0.2).collect();
        let pair = Paired::of(&before, &after);
        assert!((pair.change - 1.1).abs() < 1e-9 && pair.is_clear(10) && pair.margin < 0.1);
        assert!(!pair.is_clear(4));
    }

    #[test]
    fn no_change_is_not_clear() {
        let pair = Paired::of(&[1.0; 20], &[1.0; 20]);
        assert_eq!(pair, Paired { change: 0.0, margin: 0.0, seeds_needed: None });
        assert!(!pair.is_clear(20));
    }
}
