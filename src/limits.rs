use super::*;
use windows_sys::Win32::System::{JobObjects::*, Threading::*};

pub const RAM: [usize; 11] = [0, 2, 3, 4, 6, 8, 12, 16, 24, 32, 64];
pub fn ram_label(n: usize) -> String {
    if n == 0 {
        "Без лимита".into()
    } else {
        format!("{n} ГБ")
    }
}
fn first(mut mask: usize, n: usize) -> usize {
    let mut selected = 0;
    for _ in 0..n.min(mask.count_ones() as usize) {
        let bit = mask & mask.wrapping_neg();
        selected |= bit;
        mask ^= bit;
    }
    selected
}
pub struct Budget {
    job: HANDLE,
    available: usize,
    cpu: usize,
    ram: usize,
}
impl Drop for Budget {
    fn drop(&mut self) {
        if !self.job.is_null() {
            unsafe {
                CloseHandle(self.job);
            }
        }
    }
}
impl Budget {
    pub fn apply(prefs: &mut Prefs) -> Self {
        unsafe {
            let mut mask = 0;
            let mut system = 0;
            let process = GetCurrentProcess();
            if GetProcessAffinityMask(process, &mut mask, &mut system) == 0 {
                mask = 0
            }
            let available = mask.count_ones() as usize;
            if prefs.cpu_count >= available {
                prefs.cpu_count = 0
            }
            let mut result = Self {
                available,
                cpu: 0,
                ram: 0,
                job: null_mut(),
            };
            if std::env::args().any(|a| a == "--no-limits")
                || (prefs.cpu_count == 0 && prefs.ram_gb == 0)
            {
                return result;
            }
            let mut info = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
            if prefs.cpu_count != 0 {
                info.BasicLimitInformation.LimitFlags |= JOB_OBJECT_LIMIT_AFFINITY;
                info.BasicLimitInformation.Affinity = first(mask, prefs.cpu_count);
            }
            if prefs.ram_gb != 0 {
                info.BasicLimitInformation.LimitFlags |= JOB_OBJECT_LIMIT_JOB_MEMORY;
                info.JobMemoryLimit = prefs.ram_gb << 30;
            }
            let job = CreateJobObjectW(null(), null());
            if !job.is_null()
                && SetInformationJobObject(
                    job,
                    JobObjectExtendedLimitInformation,
                    (&info as *const JOBOBJECT_EXTENDED_LIMIT_INFORMATION).cast(),
                    std::mem::size_of_val(&info) as u32,
                ) != 0
                && AssignProcessToJobObject(job, process) != 0
            {
                result.job = job;
                result.cpu = prefs.cpu_count;
                result.ram = prefs.ram_gb;
            } else {
                if !job.is_null() {
                    CloseHandle(job);
                }
                MessageBoxW(null_mut(),wide("Windows не применила ограничения. Проверьте настройки процессоров и памяти.").as_ptr(),wide("Avello").as_ptr(),MB_OK|MB_ICONWARNING);
            }
            result
        }
    }
    pub fn has_active_limits(&self) -> bool {
        self.cpu != 0 || self.ram != 0
    }
    pub fn usage_ratio(&self) -> Option<(u64, u64)> {
        if self.ram == 0 || self.job.is_null() {
            return None;
        }
        let mut info = JOBOBJECT_LIMIT_VIOLATION_INFORMATION::default();
        let ok = unsafe {
            QueryInformationJobObject(
                self.job,
                JobObjectLimitViolationInformation,
                (&mut info as *mut JOBOBJECT_LIMIT_VIOLATION_INFORMATION).cast(),
                std::mem::size_of_val(&info) as u32,
                null_mut(),
            )
        };
        (ok != 0).then_some((info.JobMemory, (self.ram as u64) << 30))
    }
    pub fn cpu_label(&self, n: usize) -> String {
        if n == 0 {
            format!("Все ({})", self.available)
        } else {
            format!("{n} из {}", self.available)
        }
    }
}
impl Browser {
    pub fn limit_menu(&mut self, cpu: bool) {
        let active = if cpu {
            self.budget.cpu
        } else {
            self.budget.ram
        };
        let selected = if cpu {
            self.prefs.cpu_count
        } else {
            self.prefs.ram_gb
        };
        let label = |n| {
            if cpu {
                self.budget.cpu_label(n)
            } else {
                ram_label(n)
            }
        };
        let options: Vec<usize> = if cpu {
            (0..self.budget.available.max(1)).collect()
        } else {
            RAM.to_vec()
        };
        let titles: Vec<_> = options
            .iter()
            .map(|&n| {
                format!(
                    "{}{}",
                    if selected == n { "✓  " } else { "     " },
                    label(n)
                )
            })
            .collect();
        let header = format!("Сейчас · {}", label(active));
        let mut menu = vec![(header.as_str(), A::None), ("После перезапуска", A::None)];
        menu.extend(
            titles
                .iter()
                .zip(options)
                .map(|(s, n)| (s.as_str(), A::Item(n))),
        );
        let A::Item(n) = actions::choose(self.h, &menu) else {
            return;
        };
        if n == selected {
            return;
        }
        if cpu {
            self.prefs.cpu_count = n
        } else {
            if n != 0
                && unsafe {
                    MessageBoxW(self.h,wide(&format!("Ограничить выделенную память процессов Avello до {n} ГБ после перезапуска?\n\nПамять не резервируется. При нехватке памяти вкладки или браузер могут закрыться с потерей несохранённых данных. Для запуска без лимитов используйте --no-limits.")).as_ptr(),wide("Avello · Лимит памяти").as_ptr(),MB_YESNO|MB_DEFBUTTON2|MB_ICONWARNING)
                } != IDYES
            {
                return;
            }
            self.prefs.ram_gb = n
        }
        self.dirty = true;
        self.save();
        if !self.dirty {
            self.notify("Изменения после перезапуска")
        }
    }
}
#[test]
fn masks() {
    assert_eq!(first(0b101010, 2), 0b1010);
    assert_eq!(first(usize::MAX, 64), usize::MAX);
    assert_eq!(first(5, 0), 0);
}

#[test]
fn job_roundtrip() {
    unsafe {
        let h = CreateJobObjectW(null(), null());
        assert!(!h.is_null());
        let mut spec = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
        spec.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_JOB_MEMORY;
        spec.JobMemoryLimit = 4usize << 30;
        let size = std::mem::size_of_val(&spec) as u32;
        assert_ne!(
            SetInformationJobObject(
                h,
                JobObjectExtendedLimitInformation,
                (&spec as *const JOBOBJECT_EXTENDED_LIMIT_INFORMATION).cast(),
                size
            ),
            0
        );
        let mut actual = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
        assert_ne!(
            QueryInformationJobObject(
                h,
                JobObjectExtendedLimitInformation,
                (&mut actual as *mut JOBOBJECT_EXTENDED_LIMIT_INFORMATION).cast(),
                size,
                null_mut()
            ),
            0
        );
        CloseHandle(h);
        assert_eq!(actual.JobMemoryLimit, spec.JobMemoryLimit);
    }
}
