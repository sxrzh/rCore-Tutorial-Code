use alloc::{vec, vec::Vec};

/// Deadlock detector
#[derive(Clone)]
pub struct DeadLockDetector {
    /// deadlock detector enabled?
    enabled: bool,
    /// count current available resource j 
    available: Vec<usize>,
    /// count of resource j (allocated, needed) by thread i 
    alloc_need: Vec<Vec<(usize, usize)>>,
}

// the current implementation is incompatible with waittid() 

impl DeadLockDetector {
    /// create a new detector
    pub fn new() -> Self {
        Self {
            enabled: false,
            available: vec![],
            alloc_need: vec![],
        }
    }

    fn adjust_size(&mut self, tid: usize, res: usize) {
        let thread_cnt = self.alloc_need.len();
        let mut res_cnt = self.available.len();
        if res >= res_cnt {
            res_cnt = res + 1;
            self.available.resize(res_cnt, 0);
            for i in 0..thread_cnt {
                self.alloc_need[i].resize(res_cnt, (0usize, 0usize));
            }
        }
        if tid >= thread_cnt {
            let thread_cnt = tid + 1;
            self.alloc_need.resize(thread_cnt, vec!((0, 0); res_cnt));
        }
    }

    /// enable or disable dl-detector
    pub fn enable(&mut self, enabled: bool) {
        self.enabled = enabled;
    }

    /// create a number of new resources
    pub fn create(&mut self, res: usize, cnt: usize) {
        if !self.enabled {
            return ;
        }
        self.adjust_size(0, res);
        self.available[res] += cnt;
    }

    /// add a new need
    pub fn need(&mut self, tid: usize, res: usize, cnt: usize) {
        if !self.enabled {
            return ;
        }
        self.adjust_size(tid, res);
        self.alloc_need[tid][res].1 += cnt;
    }

    /// revert a need
    pub fn unneed(&mut self, tid: usize, res: usize, cnt: usize) {
        if !self.enabled {
            return ;
        }
        self.adjust_size(tid, res);
        assert!(self.alloc_need[tid][res].1 >= 1);
        self.alloc_need[tid][res].1 -= cnt;
    }
    
    /// thread gets some resources
    pub fn alloc(&mut self, tid: usize, res: usize, cnt: usize) {
        if !self.enabled {
            return ;
        }
        self.adjust_size(tid, res);
        assert!(self.alloc_need[tid][res].1 >= cnt);
        assert!(self.available[res] >= cnt);
        self.alloc_need[tid][res].1 -= cnt;
        self.available[res] -= cnt;
        self.alloc_need[tid][res].0 += cnt;
    }

    /// thread releases some resources
    pub fn dealloc(&mut self, tid: usize, res: usize, cnt: usize) {
        if !self.enabled {
            return ;
        }
        self.adjust_size(tid, res);
        assert!(self.alloc_need[tid][res].0 >= cnt);
        self.alloc_need[tid][res].0 -= cnt;
        self.available[res] += cnt;
    }

    /// detect whether there exists dead lock
    pub fn detect(&self) -> bool {
        if !self.enabled {
            return false;
        }
    
        let thread_cnt = self.alloc_need.len();
        let res_cnt = self.available.len();

        // Step 1: init
        let mut work = self.available.clone();
        let mut finish: Vec<bool> = vec![false; thread_cnt];

        for _round in 0..thread_cnt {
            // Step 2: try to find a thread that can be satisfied
            if let Some(i) = (0..thread_cnt).find( |&i| {
                !finish[i] && (0..res_cnt).all( |j|
                    self.alloc_need[i][j].1 <= work[j] 
                )
            }) {
                // Step 3: simulate that the thread has been finished
                for j in 0..res_cnt {
                    work[j] += self.alloc_need[i][j].0;
                }
                finish[i] = true;
            }
            else {
                // no thread can be satisfied, then everything will never change
                return true;
            }
        }

        // all threads can be finished
        false
    }
}