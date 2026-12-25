// Port of KiCad 10.0.8 thirdparty/nanoflann/nanoflann.hpp (KDTreeSingleIndexAdaptor in two dimensions with
// L2_Simple_Adaptor<double>, the default leaf size, buildIndex, divideTree, middleSplit_, planeSplit, computeMinMax,
// computeBoundingBox, computeInitialDistances, knnSearch with KNNResultSet, searchLevel).

const LEAF_MAX_SIZE: usize = 10;
const DIMS: usize = 2;

fn accum_dist(a: f64, b: f64) -> f64 {
    (a - b) * (a - b)
}

#[derive(Clone, Copy, Debug, Default)]
struct Interval {
    low: f64,
    high: f64,
}

type BoundingBox = [Interval; DIMS];

#[derive(Debug)]
enum Node {
    Leaf { left: usize, right: usize },
    Split { divfeat: usize, divlow: f64, divhigh: f64, child1: usize, child2: usize },
}

#[derive(Debug)]
pub struct KdTree2 {
    points: Vec<[f64; DIMS]>,
    v_acc: Vec<usize>,
    nodes: Vec<Node>,
    root: Option<usize>,
    root_bbox: BoundingBox,
}

struct KnnResultSet {
    indices: Vec<usize>,
    dists: Vec<f64>,
    capacity: usize,
}

impl KnnResultSet {
    fn add_point(&mut self, dist: f64, index: usize) {
        let mut i = self.indices.len();
        while i > 0 && self.dists[i - 1] > dist {
            i -= 1;
        }
        if i < self.capacity {
            self.indices.insert(i, index);
            self.dists.insert(i, dist);
            self.indices.truncate(self.capacity);
            self.dists.truncate(self.capacity);
        }
    }

    fn worst_dist(&self) -> f64 {
        if self.indices.len() < self.capacity || self.indices.is_empty() { f64::MAX } else { self.dists[self.indices.len() - 1] }
    }
}

impl KdTree2 {
    pub fn new(points: Vec<[f64; DIMS]>) -> KdTree2 {
        let size = points.len();
        let mut tree = KdTree2 { v_acc: (0..size).collect(), points, nodes: Vec::new(), root: None, root_bbox: BoundingBox::default() };
        if size == 0 {
            return tree;
        }
        let mut bbox = tree.compute_bounding_box();
        tree.root = Some(tree.divide_tree(0, size, &mut bbox));
        tree.root_bbox = bbox;
        tree
    }

    fn get(&self, index: usize, dim: usize) -> f64 {
        self.points[index][dim]
    }

    fn compute_bounding_box(&self) -> BoundingBox {
        let mut bbox = BoundingBox::default();
        for (dim, interval) in bbox.iter_mut().enumerate() {
            let value = self.get(self.v_acc[0], dim);
            *interval = Interval { low: value, high: value };
        }
        for k in 1..self.points.len() {
            for (dim, interval) in bbox.iter_mut().enumerate() {
                let value = self.get(self.v_acc[k], dim);
                if value < interval.low {
                    interval.low = value;
                }
                if value > interval.high {
                    interval.high = value;
                }
            }
        }
        bbox
    }

    fn compute_min_max(&self, ind: usize, count: usize, element: usize) -> (f64, f64) {
        let mut min_elem = self.get(self.v_acc[ind], element);
        let mut max_elem = min_elem;
        for i in 1..count {
            let value = self.get(self.v_acc[ind + i], element);
            if value < min_elem {
                min_elem = value;
            }
            if value > max_elem {
                max_elem = value;
            }
        }
        (min_elem, max_elem)
    }

    fn divide_tree(&mut self, left: usize, right: usize, bbox: &mut BoundingBox) -> usize {
        if right - left <= LEAF_MAX_SIZE {
            for (dim, interval) in bbox.iter_mut().enumerate() {
                let value = self.get(self.v_acc[left], dim);
                *interval = Interval { low: value, high: value };
            }
            for k in left + 1..right {
                for (dim, interval) in bbox.iter_mut().enumerate() {
                    let value = self.get(self.v_acc[k], dim);
                    if interval.low > value {
                        interval.low = value;
                    }
                    if interval.high < value {
                        interval.high = value;
                    }
                }
            }
            self.nodes.push(Node::Leaf { left, right });
            return self.nodes.len() - 1;
        }
        let (idx, cutfeat, cutval) = self.middle_split(left, right - left, bbox);
        let mut left_bbox = *bbox;
        left_bbox[cutfeat].high = cutval;
        let child1 = self.divide_tree(left, left + idx, &mut left_bbox);
        let mut right_bbox = *bbox;
        right_bbox[cutfeat].low = cutval;
        let child2 = self.divide_tree(left + idx, right, &mut right_bbox);
        for dim in 0..DIMS {
            bbox[dim].low = left_bbox[dim].low.min(right_bbox[dim].low);
            bbox[dim].high = left_bbox[dim].high.max(right_bbox[dim].high);
        }
        self.nodes.push(Node::Split { divfeat: cutfeat, divlow: left_bbox[cutfeat].high, divhigh: right_bbox[cutfeat].low, child1, child2 });
        self.nodes.len() - 1
    }

    fn middle_split(&mut self, ind: usize, count: usize, bbox: &BoundingBox) -> (usize, usize, f64) {
        const EPS: f64 = 0.00001;
        let mut max_span = bbox[0].high - bbox[0].low;
        for interval in &bbox[1..] {
            let span = interval.high - interval.low;
            if span > max_span {
                max_span = span;
            }
        }
        let mut max_spread = -1.0;
        let mut cutfeat = 0;
        let (mut min_elem, mut max_elem) = (0.0, 0.0);
        for (dim, interval) in bbox.iter().enumerate() {
            let span = interval.high - interval.low;
            if span >= (1.0 - EPS) * max_span {
                let (min_dim, max_dim) = self.compute_min_max(ind, count, dim);
                let spread = max_dim - min_dim;
                if spread > max_spread {
                    cutfeat = dim;
                    max_spread = spread;
                    min_elem = min_dim;
                    max_elem = max_dim;
                }
            }
        }
        let split_val = (bbox[cutfeat].low + bbox[cutfeat].high) / 2.0;
        let cutval = if split_val < min_elem {
            min_elem
        } else if split_val > max_elem {
            max_elem
        } else {
            split_val
        };
        let (lim1, lim2) = self.plane_split(ind, count, cutfeat, cutval);
        let index = if lim1 > count / 2 {
            lim1
        } else if lim2 < count / 2 {
            lim2
        } else {
            count / 2
        };
        (index, cutfeat, cutval)
    }

    fn plane_split(&mut self, ind: usize, count: usize, cutfeat: usize, cutval: f64) -> (usize, usize) {
        let mut left = 0;
        let mut right = count - 1;
        loop {
            while left <= right && self.get(self.v_acc[ind + left], cutfeat) < cutval {
                left += 1;
            }
            while right != 0 && left <= right && self.get(self.v_acc[ind + right], cutfeat) >= cutval {
                right -= 1;
            }
            if left > right || right == 0 {
                break;
            }
            self.v_acc.swap(ind + left, ind + right);
            left += 1;
            right -= 1;
        }
        let lim1 = left;
        right = count - 1;
        loop {
            while left <= right && self.get(self.v_acc[ind + left], cutfeat) <= cutval {
                left += 1;
            }
            while right != 0 && left <= right && self.get(self.v_acc[ind + right], cutfeat) > cutval {
                right -= 1;
            }
            if left > right || right == 0 {
                break;
            }
            self.v_acc.swap(ind + left, ind + right);
            left += 1;
            right -= 1;
        }
        (lim1, left)
    }

    pub fn knn_search(&self, query: [f64; DIMS], num_closest: usize) -> Vec<(usize, f64)> {
        let mut result = KnnResultSet { indices: Vec::new(), dists: Vec::new(), capacity: num_closest };
        if let Some(root) = self.root {
            let mut dists = [0.0; DIMS];
            let mut dist = 0.0;
            for dim in 0..DIMS {
                if query[dim] < self.root_bbox[dim].low {
                    dists[dim] = accum_dist(query[dim], self.root_bbox[dim].low);
                    dist += dists[dim];
                }
                if query[dim] > self.root_bbox[dim].high {
                    dists[dim] = accum_dist(query[dim], self.root_bbox[dim].high);
                    dist += dists[dim];
                }
            }
            self.search_level(&mut result, &query, root, dist, &mut dists);
        }
        result.indices.into_iter().zip(result.dists).collect()
    }

    fn search_level(&self, result: &mut KnnResultSet, query: &[f64; DIMS], node: usize, mut mindist: f64, dists: &mut [f64; DIMS]) {
        match self.nodes[node] {
            Node::Leaf { left, right } => {
                let worst_dist = result.worst_dist();
                for i in left..right {
                    let index = self.v_acc[i];
                    let mut dist = 0.0;
                    for (dim, &value) in query.iter().enumerate() {
                        dist += accum_dist(value, self.get(index, dim));
                    }
                    if dist < worst_dist {
                        result.add_point(dist, index);
                    }
                }
            }
            Node::Split { divfeat, divlow, divhigh, child1, child2 } => {
                let value = query[divfeat];
                let diff1 = value - divlow;
                let diff2 = value - divhigh;
                let (best_child, other_child, cut_dist) =
                    if diff1 + diff2 < 0.0 { (child1, child2, accum_dist(value, divhigh)) } else { (child2, child1, accum_dist(value, divlow)) };
                self.search_level(result, query, best_child, mindist, dists);
                let dst = dists[divfeat];
                mindist = mindist + cut_dist - dst;
                dists[divfeat] = cut_dist;
                if mindist <= result.worst_dist() {
                    self.search_level(result, query, other_child, mindist, dists);
                }
                dists[divfeat] = dst;
            }
        }
    }
}
