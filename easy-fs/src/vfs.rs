use super::{
    block_cache_sync_all, get_block_cache, BlockDevice, DirEntry, DiskInode, DiskInodeType,
    EasyFileSystem, DIRENT_SZ,
};
use alloc::string::String;
use alloc::sync::Arc;
use alloc::vec::Vec;
use spin::{Mutex, MutexGuard};
/// Virtual filesystem layer over easy-fs
pub struct Inode {
    block_id: usize,
    block_offset: usize,
    fs: Arc<Mutex<EasyFileSystem>>,
    block_device: Arc<dyn BlockDevice>,
}

impl Inode {
    /// Create a vfs inode
    pub fn new(
        block_id: u32,
        block_offset: usize,
        fs: Arc<Mutex<EasyFileSystem>>,
        block_device: Arc<dyn BlockDevice>,
    ) -> Self {
        Self {
            block_id: block_id as usize,
            block_offset,
            fs,
            block_device,
        }
    }
    /// Call a function over a disk inode to read it
    fn read_disk_inode<V>(&self, f: impl FnOnce(&DiskInode) -> V) -> V {
        get_block_cache(self.block_id, Arc::clone(&self.block_device))
            .lock()
            .read(self.block_offset, f)
    }
    /// Call a function over a disk inode to modify it
    fn modify_disk_inode<V>(&self, f: impl FnOnce(&mut DiskInode) -> V) -> V {
        get_block_cache(self.block_id, Arc::clone(&self.block_device))
            .lock()
            .modify(self.block_offset, f)
    }
    /// Find inode under a disk inode by name
    fn find_inode_id(&self, name: &str, disk_inode: &DiskInode) -> Option<u32> {
        // assert it is a directory
        log::info!("now Inode::find_inode_id({})", name);
        assert!(disk_inode.is_dir());
        let file_count = (disk_inode.size as usize) / DIRENT_SZ;
        let mut dirent = DirEntry::empty();
        for i in 0..file_count {
            assert_eq!(
                disk_inode.read_at(DIRENT_SZ * i, dirent.as_bytes_mut(), &self.block_device,),
                DIRENT_SZ,
            );
            if dirent.name() == name {
                log::info!("({}) found: i = {}, entry = ({}, {})", name, i, dirent.name(), dirent.inode_id());
                return Some(dirent.inode_id() as u32);
            }
        }
        log::info!("({}) not found", name);
        None
    }
    /// Swap-remove inode under a disk inode by name
    fn remove_inode_id(&self, name: &str, disk_inode: &mut DiskInode) -> Option<u32> {
        // assert it is a directory
        log::info!("now Inode::remove_inode_id({})", name);
        assert!(disk_inode.is_dir());
        let file_count = (disk_inode.size as usize) / DIRENT_SZ;
        let mut dirent = DirEntry::empty();
        let mut id = None;
        for i in 0..file_count {
            assert_eq!(
                disk_inode.read_at(DIRENT_SZ * i, dirent.as_bytes_mut(), &self.block_device,),
                DIRENT_SZ,
            );
            if dirent.name() == name {
                log::info!("in remove: ({}) found: i = {}, entry = ({}, {})", name, i, dirent.name(), dirent.inode_id());
                id = Some((i, dirent.inode_id() as u32));
                break;
            }
        }
        if let Some((index, inode_id)) = id {
            log::info!("remove_inode_id: index = {}, inode_id = {}", index, inode_id);
            
            // let mut dirent_last = DirEntry::empty();
            // assert_eq!(
            //     disk_inode.read_at(DIRENT_SZ * (file_count - 1), dirent_last.as_bytes_mut(), &self.block_device,),
            //     DIRENT_SZ,
            // );
            // assert_eq!(
            //     disk_inode.write_at(DIRENT_SZ * index, dirent_last.as_bytes(), &self.block_device),
            //     DIRENT_SZ,
            // );
            // log::info!("swapped {} with {}", index, file_count - 1);

            // TEMP
            assert_eq!(
                disk_inode.write_at(DIRENT_SZ * index, DirEntry::empty().as_bytes(), &self.block_device),
                DIRENT_SZ,
            );

            // let data_blocks_dealloc = disk_inode.shrink_size(((file_count - 1) * DIRENT_SZ) as u32, &self.block_device);
            // for data_block in data_blocks_dealloc.into_iter() {
            //     self.fs.lock().dealloc_data(data_block);
            // }
            log::info!("remove_inode_id will return Some({})", inode_id);
            Some(inode_id)
        }
        else {
            log::info!("remove: ({}) not found", name);
            None
        }
    }
    /// Find inode under current inode by name
    pub fn find(&self, name: &str) -> Option<Arc<Inode>> {
        let fs = self.fs.lock();
        self.read_disk_inode(|disk_inode| {
            self.find_inode_id(name, disk_inode).map(|inode_id| {
                let (block_id, block_offset) = fs.get_disk_inode_pos(inode_id);
                Arc::new(Self::new(
                    block_id,
                    block_offset,
                    self.fs.clone(),
                    self.block_device.clone(),
                ))
            })
        })
    }
    /// Increase the size of a disk inode
    fn increase_size(
        &self,
        new_size: u32,
        disk_inode: &mut DiskInode,
        fs: &mut MutexGuard<EasyFileSystem>,
    ) {
        if new_size < disk_inode.size {
            return;
        }
        let blocks_needed = disk_inode.blocks_num_needed(new_size);
        let mut v: Vec<u32> = Vec::new();
        for _ in 0..blocks_needed {
            v.push(fs.alloc_data());
        }
        disk_inode.increase_size(new_size, v, &self.block_device);
    }
    /// Create inode under current inode by name
    pub fn create(&self, name: &str) -> Option<Arc<Inode>> {
        let mut fs = self.fs.lock();
        let op = |root_inode: &DiskInode| {
            // assert it is a directory
            assert!(root_inode.is_dir());
            // has the file been created?
            self.find_inode_id(name, root_inode)
        };
        if self.read_disk_inode(op).is_some() {
            return None;
        }
        // create a new file
        // alloc a inode with an indirect block
        let new_inode_id = fs.alloc_inode();
        // initialize inode
        let (new_inode_block_id, new_inode_block_offset) = fs.get_disk_inode_pos(new_inode_id);
        get_block_cache(new_inode_block_id as usize, Arc::clone(&self.block_device))
            .lock()
            .modify(new_inode_block_offset, |new_inode: &mut DiskInode| {
                new_inode.initialize(DiskInodeType::File);
            });
        self.modify_disk_inode(|root_inode| {
            // append file in the dirent
            let file_count = (root_inode.size as usize) / DIRENT_SZ;
            let new_size = (file_count + 1) * DIRENT_SZ;
            // increase size
            self.increase_size(new_size as u32, root_inode, &mut fs);
            // write dirent
            let dirent = DirEntry::new(name, new_inode_id);
            root_inode.write_at(
                file_count * DIRENT_SZ,
                dirent.as_bytes(),
                &self.block_device,
            );
        });

        let (block_id, block_offset) = fs.get_disk_inode_pos(new_inode_id);
        block_cache_sync_all();
        // return inode
        Some(Arc::new(Self::new(
            block_id,
            block_offset,
            self.fs.clone(),
            self.block_device.clone(),
        )))
        // release efs lock automatically by compiler
    }
    /// Create hard link under current inode by old and new name
    pub fn link(&self, old_name: &str, new_name: &str) -> bool {
        if old_name == new_name {
            return false;
        }

        // When new_name (not equal to old_name) has already existed in this directory, the behavior is undefined

        let mut fs = self.fs.lock();
        if let Some(inode_id) = self.read_disk_inode( |disk_inode|
            self.find_inode_id(old_name, disk_inode)
        ) {
            self.modify_disk_inode(|disk_inode| -> bool {
                // append file
                let file_count = (disk_inode.size as usize) / DIRENT_SZ;
                let new_size = (file_count + 1) * DIRENT_SZ;

                // increase size
                self.increase_size(new_size as u32, disk_inode, &mut fs);

                // write dirent
                let dirent = DirEntry::new(new_name, inode_id);
                if disk_inode.write_at(
                    file_count * DIRENT_SZ,
                    dirent.as_bytes(),
                    &self.block_device
                ) == dirent.as_bytes().len() {
                    // increase nlink
                    let (block_id, block_offset) = fs.get_disk_inode_pos(inode_id);
                    get_block_cache(block_id as usize, Arc::clone(&self.block_device))
                        .lock()
                        .modify(block_offset, |inode: &mut DiskInode| {
                            inode.nlink += 1;
                        });
                    true
                }
                else {
                    false
                }
            })
        }
        else {
            false
        }
    }
    /// Unlink a name with its inode
    pub fn unlink(&self, name: &str) -> bool {
        log::info!("Inode::unlink {}", name);
        let mut fs = self.fs.lock();
        let mut inode_to_dealloc = None;
        if self.modify_disk_inode(|disk_inode| -> bool {
            if let Some(inode_id) = self.remove_inode_id(name, disk_inode) {
                log::info!("remove_inode_id returned Some({})", inode_id);
                let (block_id, block_offset) = fs.get_disk_inode_pos(inode_id);

                get_block_cache(block_id as usize, Arc::clone(&self.block_device))
                    .lock()
                    .modify(block_offset, |inode: &mut DiskInode| {
                        log::info!("before: file inode.nlink = {}", inode.nlink);
                        inode.nlink -= 1;
                        log::info!("after: file inode.nlink = {}", inode.nlink);
                        if inode.nlink == 0 {
                            inode_to_dealloc = Some(inode_id);
                            log::info!("will dealloc {}", inode_id);
                        }
                        log::info!("lambda end");
                    });
                log::info!("modify_disk_inode end!");
                true
            }
            else {
                false
            }
        }) {
            if let Some(inode_id) = inode_to_dealloc {
                log::info!("inode_to_dealloc = Some({})", inode_id);

                log::info!("will deallocate blocks of {}", inode_id);
                let (block_id, block_offset) = fs.get_disk_inode_pos(inode_id);
                get_block_cache(block_id as usize, Arc::clone(&self.block_device))
                    .lock()
                    .modify(block_offset, |inode: &mut DiskInode| {
                        log::info!("will begin clear_size");
                        let data_blocks_dealloc = inode.clear_size(&self.block_device);
                        log::info!("will begin dealloc_data");
                        // do not deallocate data blocks to avoid being too slow
                        for data_block in data_blocks_dealloc.into_iter() {
                            fs.dealloc_data_no_zero(data_block);
                        }
                        log::info!("deallocated blocks of inode");
                    });
                
                log::info!("will deallocate inode {}", inode_id);
                fs.dealloc_inode(inode_id);
                log::info!("deallocated inode");
            }
            true
        }
        else {
            false
        }
    }
    /// Collect file status: (device, inode, mode, nlink)
    pub fn stat(&self) -> (u64, u32, DiskInodeType, u32) {
        let dev: u64 = 0;

        let fs = self.fs.lock();
        let ino = fs.get_disk_inode_id(self.block_id as u32, self.block_offset);
        self.read_disk_inode(
            |disk_inode| (
                dev,
                ino,
                if disk_inode.is_file() {DiskInodeType::File} else {DiskInodeType::Directory},
                disk_inode.nlink,
            )
        )
    }
    /// List inodes under current inode
    pub fn ls(&self) -> Vec<String> {
        let _fs = self.fs.lock();
        self.read_disk_inode(|disk_inode| {
            let file_count = (disk_inode.size as usize) / DIRENT_SZ;
            let mut v: Vec<String> = Vec::new();
            for i in 0..file_count {
                let mut dirent = DirEntry::empty();
                assert_eq!(
                    disk_inode.read_at(i * DIRENT_SZ, dirent.as_bytes_mut(), &self.block_device,),
                    DIRENT_SZ,
                );
                v.push(String::from(dirent.name()));
            }
            v
        })
    }
    /// Read data from current inode
    pub fn read_at(&self, offset: usize, buf: &mut [u8]) -> usize {
        let _fs = self.fs.lock();
        self.read_disk_inode(|disk_inode| disk_inode.read_at(offset, buf, &self.block_device))
    }
    /// Write data to current inode
    pub fn write_at(&self, offset: usize, buf: &[u8]) -> usize {
        let mut fs = self.fs.lock();
        let size = self.modify_disk_inode(|disk_inode| {
            self.increase_size((offset + buf.len()) as u32, disk_inode, &mut fs);
            disk_inode.write_at(offset, buf, &self.block_device)
        });
        block_cache_sync_all();
        size
    }
    /// Clear the data in current inode
    pub fn clear(&self) {
        let mut fs = self.fs.lock();
        self.modify_disk_inode(|disk_inode| {
            let size = disk_inode.size;
            let data_blocks_dealloc = disk_inode.clear_size(&self.block_device);
            assert!(data_blocks_dealloc.len() == DiskInode::total_blocks(size) as usize);
            for data_block in data_blocks_dealloc.into_iter() {
                fs.dealloc_data(data_block);
            }
        });
        block_cache_sync_all();
    }
}
