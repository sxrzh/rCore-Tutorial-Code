# Chapter8 练习报告

## 编程作业

### 实现死锁检测

三个数据结构封装成 `DeadlockDetector` 结构体，作为 `ProcessControlBlockInner` 的成员。在创建新的 mutex/semaphore 时增加 Available，在 lock/down 操作前先增加 Need 并跑一次算法检测死锁，有死锁则撤销增加的 Need。如果无死锁，lock/down 成功后撤销增加的 Need 并增加 Allocation，减少 Available。在 unlock/up 操作后减少 Allocation，增加 Available。

## 问答作业

1. 在我们的多线程实现中，当主线程 (即 0 号线程) 退出时，视为整个进程退出， 此时需要结束该进程管理的所有线程并回收其资源。
    - 需要回收的资源有哪些？ 
    - 其他线程的 TaskControlBlock 可能在哪些位置被引用，分别是否需要回收，为什么？

> - 需要回收：
>   - 进程 PID 编号
>   - 进程的 MemorySet 中 MapArea 映射到的的所有 PPN 及对应内存空间
>   - 持有的子进程的引用计数
>   - fd_table 中持有的文件引用计数（包括 OSInose 和 Pipe）
>   - task_res_allocator 的 recycled 队列占用内核堆
>   - mutex_list, semaphore_list, condvar_list 中的 mutex、semaphore、condvar
>   - 进程 ProcessControlBlock、ProcessControlBlockInner 及其中的各种结构体本身占用的内核堆空间
>   - 所有线程的 TrapContext、用户栈、内核栈
>   - 所有线程的 TaskControlBlock、TaskControlBlockInner 及其中各种结构体本身占用的内核堆空间
> - 其他线程的 TaskControlBlock 被引用位置：
>   - TimerCondVar 引用正在 sleep 的线程的 TCB，需要回收
>   - TaskManager::ready_queue 引用所有线程的 TCB，需要回收
>   - ProcessControlBlockInner::tasks 引用进程中所有线程的 TCB，以及 PCB 引用的 MutexBlocking/Semaphore/Condvar 引用正在等待的线程的 TCB，需要回收（在进程的 PCB 被回收时会同时被回收）

2. 对比以下两种 Mutex 中的实现，二者有什么区别？这些区别可能会导致什么问题？

```rust
impl Mutex for Mutex1 {
    fn lock(&self) {
        loop {
            let mut mutex_inner = self.inner.exclusive_access();
            if mutex_inner.locked {
                mutex_inner.wait_queue.push_back(current_task().unwrap());
                drop(mutex_inner);
                block_current_and_run_next();
            } else {
                mutex_inner.locked = true;
                break;
            }
        }
    }

    fn unlock(&self) {
        let mut mutex_inner = self.inner.exclusive_access();
        assert!(mutex_inner.locked);
        mutex_inner.locked = false;
        if let Some(waking_task) = mutex_inner.wait_queue.pop_front() {
            add_task(waking_task);
        }
    }
}

impl Mutex for Mutex2 {
    fn lock(&self) {
        let mut mutex_inner = self.inner.exclusive_access();
        if mutex_inner.locked {
            mutex_inner.wait_queue.push_back(current_task().unwrap());
            drop(mutex_inner);
            block_current_and_run_next();
        } else {
            mutex_inner.locked = true;
        }
    }

    fn unlock(&self) {
        let mut mutex_inner = self.inner.exclusive_access();
        assert!(mutex_inner.locked);
        if let Some(waking_task) = mutex_inner.wait_queue.pop_front() {
            add_task(waking_task);
        } else {
            mutex_inner.locked = false;
        }
    }
}
```

> unlock 时，两个 Mutex 都将正在等待的下一个线程 `add_task` 加入线程调度队列，但是 Mutex1 在其他线程运行时 locked 为 false，Mutex2 在其他线程运行时 locked 为 true，只有所有等待的线程都运行完时 locked 才置为 false。在 Mutex1 实现中，unlock 后，在 waking_task 被唤醒前，其他线程中也可能有线程 lock 了这个 Mutex1，此时 waking_task 被唤醒时这个 mutex 仍然被占用，因此需要 loop 再次进入等待。
> Mutex1 的实现可能会导致出现过多无用的线程调度（同一个 lock 可能多次进入线程调度队列），增加开销；同时在 lock 后、unlock 执行前其他线程的 lock 会比旧的 lock 先得到 mutex，可能不够公平。

## 荣誉准则

1. 在完成本次实验的过程（含此前学习的过程）中，我曾分别与 **以下各位** 就（与本次实验相关的）以下方面做过交流，还在代码中对应的位置以注释形式记录了具体的交流对象及内容：

> 无

2. 此外，我也参考了 **以下资料** ，还在代码中对应的位置以注释形式记录了具体的参考来源及内容：

> 无

3. 我独立完成了本次实验除以上方面之外的所有工作，包括代码与文档。 我清楚地知道，从以上方面获得的信息在一定程度上降低了实验难度，可能会影响起评分。

4. 我从未使用过他人的代码，不管是原封不动地复制，还是经过了某些等价转换。 我未曾也不会向他人（含此后各届同学）复制或公开我的实验代码，我有义务妥善保管好它们。 我提交至本实验的评测系统的代码，均无意于破坏或妨碍任何计算机系统的正常运转。 我清楚地知道，以上情况均为本课程纪律所禁止，若违反，对应的实验成绩将按“-100”分计。
