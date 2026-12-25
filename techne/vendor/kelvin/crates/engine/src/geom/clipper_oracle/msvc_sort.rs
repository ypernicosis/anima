// Port of std::sort from the Microsoft C++ Standard Library 14.51 (<algorithm>, <__msvc_heap_algorithms.hpp>).
// Microsoft STL is copyright Microsoft Corporation and is under the Apache License 2.0 with LLVM Exception.
// Clipper2 sorts its intersection list with std::sort, which is not stable. The order of equal
// elements decides the output, so the port must reproduce the library that built the oracle.

const ISORT_MAX: usize = 32;

pub fn sort<T: Copy, F: FnMut(&T, &T) -> bool>(v: &mut [T], mut pred: F) {
    let len = v.len();
    sort_unchecked(v, 0, len, len as isize, &mut pred);
}

fn sort_unchecked<T: Copy, F: FnMut(&T, &T) -> bool>(
    v: &mut [T],
    mut first: usize,
    mut last: usize,
    mut ideal: isize,
    pred: &mut F,
) {
    loop {
        if last - first <= ISORT_MAX {
            insertion_sort_unchecked(v, first, last, pred);
            return;
        }

        if ideal <= 0 {
            make_heap_unchecked(v, first, last, pred);
            sort_heap_unchecked(v, first, last, pred);
            return;
        }

        let (mid_first, mid_second) = partition_by_median_guess_unchecked(v, first, last, pred);

        ideal = (ideal >> 1) + (ideal >> 2);

        if mid_first - first < last - mid_second {
            sort_unchecked(v, first, mid_first, ideal, pred);
            first = mid_second;
        } else {
            sort_unchecked(v, mid_second, last, ideal, pred);
            last = mid_first;
        }
    }
}

fn insertion_sort_unchecked<T: Copy, F: FnMut(&T, &T) -> bool>(v: &mut [T], first: usize, last: usize, pred: &mut F) {
    if first == last {
        return;
    }
    let mut mid = first;
    loop {
        mid += 1;
        if mid == last {
            break;
        }
        let mut hole = mid;
        let val = v[mid];
        if pred(&val, &v[first]) {
            v.copy_within(first..mid, first + 1);
            v[first] = val;
        } else {
            let mut prev = hole;
            loop {
                prev -= 1;
                if !pred(&val, &v[prev]) {
                    break;
                }
                v[hole] = v[prev];
                hole = prev;
            }
            v[hole] = val;
        }
    }
}

fn med3_unchecked<T: Copy, F: FnMut(&T, &T) -> bool>(v: &mut [T], first: usize, mid: usize, last: usize, pred: &mut F) {
    if pred(&v[mid], &v[first]) {
        v.swap(mid, first);
    }
    if pred(&v[last], &v[mid]) {
        v.swap(last, mid);
        if pred(&v[mid], &v[first]) {
            v.swap(mid, first);
        }
    }
}

fn guess_median_unchecked<T: Copy, F: FnMut(&T, &T) -> bool>(
    v: &mut [T],
    first: usize,
    mid: usize,
    last: usize,
    pred: &mut F,
) {
    let count = last - first;
    if 40 < count {
        let step = (count + 1) >> 3;
        let two_step = step << 1;
        med3_unchecked(v, first, first + step, first + two_step, pred);
        med3_unchecked(v, mid - step, mid, mid + step, pred);
        med3_unchecked(v, last - two_step, last - step, last, pred);
        med3_unchecked(v, first + step, mid, last - step, pred);
    } else {
        med3_unchecked(v, first, mid, last, pred);
    }
}

fn partition_by_pivot_unchecked<T: Copy, F: FnMut(&T, &T) -> bool>(
    v: &mut [T],
    first: usize,
    pfirst_in: usize,
    last: usize,
    pred: &mut F,
) -> (usize, usize) {
    let mut pfirst = pfirst_in;
    let mut plast = pfirst + 1;

    while first < pfirst && !pred(&v[pfirst - 1], &v[pfirst]) && !pred(&v[pfirst], &v[pfirst - 1]) {
        pfirst -= 1;
    }

    while plast < last && !pred(&v[plast], &v[pfirst]) && !pred(&v[pfirst], &v[plast]) {
        plast += 1;
    }

    let mut gfirst = plast;
    let mut glast = pfirst;

    loop {
        while gfirst < last {
            if pred(&v[pfirst], &v[gfirst]) {
            } else if pred(&v[gfirst], &v[pfirst]) {
                break;
            } else if plast != gfirst {
                v.swap(plast, gfirst);
                plast += 1;
            } else {
                plast += 1;
            }
            gfirst += 1;
        }

        while first < glast {
            let glast_prev = glast - 1;
            if pred(&v[glast_prev], &v[pfirst]) {
            } else if pred(&v[pfirst], &v[glast_prev]) {
                break;
            } else {
                pfirst -= 1;
                if pfirst != glast_prev {
                    v.swap(pfirst, glast_prev);
                }
            }
            glast -= 1;
        }

        if glast == first && gfirst == last {
            return (pfirst, plast);
        }

        if glast == first {
            if plast != gfirst {
                v.swap(pfirst, plast);
            }
            plast += 1;
            v.swap(pfirst, gfirst);
            pfirst += 1;
            gfirst += 1;
        } else if gfirst == last {
            glast -= 1;
            pfirst -= 1;
            if glast != pfirst {
                v.swap(glast, pfirst);
            }
            plast -= 1;
            v.swap(pfirst, plast);
        } else {
            glast -= 1;
            v.swap(gfirst, glast);
            gfirst += 1;
        }
    }
}

fn partition_by_median_guess_unchecked<T: Copy, F: FnMut(&T, &T) -> bool>(
    v: &mut [T],
    first: usize,
    last: usize,
    pred: &mut F,
) -> (usize, usize) {
    let mid = first + ((last - first) >> 1);
    guess_median_unchecked(v, first, mid, last - 1, pred);
    partition_by_pivot_unchecked(v, first, mid, last, pred)
}

fn push_heap_by_index<T: Copy, F: FnMut(&T, &T) -> bool>(
    v: &mut [T],
    first: usize,
    mut hole: isize,
    top: isize,
    val: T,
    pred: &mut F,
) {
    let mut idx = (hole - 1) >> 1;
    while top < hole && pred(&v[first + idx as usize], &val) {
        v[first + hole as usize] = v[first + idx as usize];
        hole = idx;
        idx = (hole - 1) >> 1;
    }
    v[first + hole as usize] = val;
}

fn pop_heap_hole_by_index<T: Copy, F: FnMut(&T, &T) -> bool>(
    v: &mut [T],
    first: usize,
    mut hole: isize,
    bottom: isize,
    val: T,
    pred: &mut F,
) {
    let top = hole;
    let mut idx = hole;
    let max_sequence_non_leaf = (bottom - 1) >> 1;
    while idx < max_sequence_non_leaf {
        idx = 2 * idx + 2;
        if pred(&v[first + idx as usize], &v[first + (idx - 1) as usize]) {
            idx -= 1;
        }
        v[first + hole as usize] = v[first + idx as usize];
        hole = idx;
    }

    if idx == max_sequence_non_leaf && bottom % 2 == 0 {
        v[first + hole as usize] = v[first + (bottom - 1) as usize];
        hole = bottom - 1;
    }

    push_heap_by_index(v, first, hole, top, val, pred);
}

fn pop_heap_unchecked<T: Copy, F: FnMut(&T, &T) -> bool>(v: &mut [T], first: usize, last: usize, pred: &mut F) {
    if 2 <= last - first {
        let last = last - 1;
        let val = v[last];
        v[last] = v[first];
        pop_heap_hole_by_index(v, first, 0, (last - first) as isize, val, pred);
    }
}

fn make_heap_unchecked<T: Copy, F: FnMut(&T, &T) -> bool>(v: &mut [T], first: usize, last: usize, pred: &mut F) {
    let bottom = (last - first) as isize;
    let mut hole = bottom >> 1;
    while hole > 0 {
        hole -= 1;
        let val = v[first + hole as usize];
        pop_heap_hole_by_index(v, first, hole, bottom, val, pred);
    }
}

fn sort_heap_unchecked<T: Copy, F: FnMut(&T, &T) -> bool>(v: &mut [T], first: usize, mut last: usize, pred: &mut F) {
    while last - first >= 2 {
        pop_heap_unchecked(v, first, last, pred);
        last -= 1;
    }
}
