use super::*;

fn offer(id: u128, cost: i64) -> Pick {
    let store = Uuid::from_u128(id);
    Pick {
        store,
        offer: store,
        snapshot: store,
        product: store,
        terms: store,
        packs: 1,
        cost,
        min: 0,
        fee: 0,
        waiver: None,
    }
}

// Each row has store A then B. Enumerate assignments independently of Search.
fn exhaustive(lines: &[Vec<Pick>], single: bool) -> Option<(i64, usize)> {
    let choices = 1usize << lines.len();
    let mut best = None;
    for mask in 0..choices {
        if single && mask != 0 && mask != choices - 1 {
            continue;
        }
        let mut sums = [None, None];
        for (i, row) in lines.iter().enumerate() {
            let j = (mask >> i) & 1;
            *sums[j].get_or_insert(0_i64) += row[j].cost;
        }
        let mut total = 0;
        let mut count = 0;
        let mut valid = true;
        for (terms, sum) in lines[0].iter().zip(sums) {
            if let Some(amount) = sum {
                valid &= amount >= terms.min;
                count += 1;
                total += amount;
                if terms.waiver.is_none_or(|threshold| amount < threshold) {
                    total += terms.fee
                }
            }
        }
        let score = (total, count);
        if valid && best.is_none_or(|old| score < old) {
            best = Some(score)
        }
    }
    best
}

#[test]
fn compare_two_store_assignments() {
    for seed in 0_i64..512 {
        let a = Pick {
            min: seed % 5 * 100,
            fee: seed % 4 * 45,
            waiver: Some(500),
            ..offer(1, 0)
        };
        let b = Pick {
            min: seed % 3 * 150,
            fee: seed % 7 * 40,
            waiver: (seed % 2 == 0).then_some(600),
            ..offer(2, 0)
        };
        let lines: Vec<_> = (0..1 + seed % 7)
            .map(|i| {
                vec![
                    Pick {
                        cost: ((seed * 17 + i * 11) % 13) * 50,
                        ..a
                    },
                    Pick {
                        cost: ((seed * 23 + i * 7) % 11) * 50,
                        ..b
                    },
                ]
            })
            .collect();
        for single in [false, true] {
            let mut search = Search::default();
            assert!(search.visit(&lines, single));
            assert_eq!(
                search.best,
                exhaustive(&lines, single),
                "seed={seed} single={single}"
            );
        }
    }
}

#[test]
fn expensive_first_and_price_ties() {
    let a = Pick {
        fee: 100,
        waiver: Some(1000),
        ..offer(1, 500)
    };
    let b = Pick {
        fee: 100,
        waiver: Some(1000),
        ..offer(2, 450)
    };
    let receipt = solve(&vec![vec![a, b]; 18], false, 8100);
    assert_eq!(receipt["status"], "OK");
    assert_eq!(receipt["total_fils"], 8100);
    assert_eq!(receipt["stores"].as_array().unwrap().len(), 1);
    let zero = offer(2, 0);
    let tie = solve(&[vec![offer(1, 0), zero], vec![zero]], false, 0);
    assert_eq!(tie["stores"].as_array().unwrap().len(), 1);
    // A later choice reaches the waiver and beats the first complete quote.
    let waived = solve(&[vec![a], vec![Pick { cost: 450, ..a }, a]], false, 1000);
    assert_eq!(waived["total_fils"], 1000);
}

#[test]
#[ignore = "CI benchmark with deterministic visit budgets"]
fn pricing_benchmark() {
    use std::{hint::black_box, time::Instant};
    for (label, left, right, visits) in [("early", 100, 1000, 24), ("ties", 100, 100, 8190)] {
        let lines = vec![vec![offer(1, left), offer(2, right)]; 12];
        let expected = exhaustive(&lines, false);
        assert_eq!(expected, Some((1200, 1)));
        let mut samples = Vec::new();
        for i in 0..32 {
            let mut search = Search::default();
            let start = Instant::now();
            assert!(search.visit(black_box(&lines), false));
            let elapsed = start.elapsed();
            assert_eq!(search.best, expected);
            assert_eq!(search.visited, visits);
            if i > 0 {
                samples.push(elapsed)
            }
        }
        samples.sort_unstable();
        println!(
            "010PQR {label} visited={visits}/8190 p50={:?} p95={:?}",
            samples[15], samples[29]
        );
    }
}
