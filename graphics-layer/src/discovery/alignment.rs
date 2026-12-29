//! Lines two sequences up by their longest common subsequence.

/// One element of each sequence that the alignment pairs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AlignedPair {
    pub left_index: usize,
    pub right_index: usize,
}

/// The pairs of a longest common subsequence of `left` and `right`, in rising order.
pub fn align<Element: PartialEq>(left: &[Element], right: &[Element]) -> Vec<AlignedPair> {
    let row_length = right.len() + 1;
    // common_length[left_index * row_length + right_index]: longest common subsequence of the two tails.
    let mut common_length = vec![0u32; (left.len() + 1) * row_length];
    for left_index in (0..left.len()).rev() {
        for right_index in (0..right.len()).rev() {
            let here = left_index * row_length + right_index;
            common_length[here] = if left[left_index] == right[right_index] {
                common_length[here + row_length + 1] + 1
            } else {
                common_length[here + row_length].max(common_length[here + 1])
            };
        }
    }
    let mut pairs = Vec::new();
    let (mut left_index, mut right_index) = (0, 0);
    while left_index < left.len() && right_index < right.len() {
        let here = left_index * row_length + right_index;
        if left[left_index] == right[right_index] {
            pairs.push(AlignedPair { left_index, right_index });
            left_index += 1;
            right_index += 1;
        } else if common_length[here + row_length] >= common_length[here + 1] {
            left_index += 1;
        } else {
            right_index += 1;
        }
    }
    pairs
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pairs(left: &str, right: &str) -> Vec<(usize, usize)> {
        let (left, right): (Vec<char>, Vec<char>) = (left.chars().collect(), right.chars().collect());
        align(&left, &right)
            .iter()
            .map(|pair| (pair.left_index, pair.right_index))
            .collect()
    }

    #[test]
    fn equal_sequences_align_element_by_element() {
        assert_eq!(pairs("abc", "abc"), [(0, 0), (1, 1), (2, 2)]);
    }

    #[test]
    fn an_inserted_element_moves_the_ones_after_it() {
        assert_eq!(pairs("abcd", "abXcd"), [(0, 0), (1, 1), (2, 3), (3, 4)]);
    }

    #[test]
    fn a_changed_element_is_left_out() {
        assert_eq!(pairs("abcd", "abXd"), [(0, 0), (1, 1), (3, 3)]);
    }

    #[test]
    fn the_sequence_is_found_inside_a_longer_one() {
        assert_eq!(pairs("abc", "xxabcxx"), [(0, 2), (1, 3), (2, 4)]);
    }

    #[test]
    fn nothing_in_common_gives_no_pairs() {
        assert_eq!(pairs("abc", "xyz"), []);
        assert_eq!(pairs("", "xyz"), []);
    }
}
