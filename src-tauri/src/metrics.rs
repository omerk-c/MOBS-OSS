//! Per-server operating-system process telemetry. No global process scanning and no shell.
//! CPU is the sum across cores: on multicore hosts a Java process can exceed 100%.
use crate::{storage,AppState};
use serde::Serialize;
use std::{collections::HashMap,time::{SystemTime,UNIX_EPOCH}};
use sysinfo::{Pid,ProcessesToUpdate,System};
use tauri::{AppHandle,State};

#[derive(Serialize)]
pub struct ServerMetrics {
    pub server_id:String,
    pub running:bool,
    pub pid:Option<u32>,
    pub cpu_percent:Option<f32>,
    pub memory_bytes:Option<u64>,
    pub uptime_seconds:Option<u64>,
    pub sampled_at_ms:u64,
}

pub struct MetricsSampler {
    system:System,
    // For a newly spawned process sysinfo needs two spaced samples for CPU usage.
    last_sample:HashMap<String,(u32,u64)>,
}

impl MetricsSampler {
    pub fn new()->Self {Self{system:System::new(),last_sample:HashMap::new()}}
    fn forget(&mut self,server_id:&str){self.last_sample.remove(server_id);}
    fn sample(&mut self,server_id:&str,pid_number:u32)->Option<(Option<f32>,u64,u64)> {
        let pid=Pid::from_u32(pid_number);
        self.system.refresh_processes(ProcessesToUpdate::Some(&[pid]),true);
        let process=self.system.process(pid)?;
        let identity=(pid_number,process.start_time());
        let memory=process.memory(); // RSS in bytes; not Java -Xmx heap reservation.
        let uptime=process.run_time();
        let cpu=process.cpu_usage();
        let warmed=self.last_sample.get(server_id)==Some(&identity);
        self.last_sample.insert(server_id.to_owned(),identity);
        Some((if warmed {Some(cpu.max(0.0))} else {None},memory,uptime))
    }
}

fn now_ms()->u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_millis() as u64
}

/// Returns metrics ONLY for a server owned by MOBS and still running as a managed child.
/// Stale/exited PIDs are never treated as active servers.
#[tauri::command]
pub fn server_metrics(app:AppHandle,state:State<'_,AppState>,id:String)->Result<ServerMetrics,String>{
    storage::get(&*state.db.lock().map_err(|_|"Database busy".to_string())?,&id)?;
    let mut result=ServerMetrics{server_id:id.clone(),running:false,pid:None,
        cpu_percent:None,memory_bytes:None,uptime_seconds:None,sampled_at_ms:now_ms()};

    let session=crate::runtime::observe_process(&app,&id,None)?;
    let mut sampler=state.metrics.lock().map_err(|_|"Metrics sampler busy".to_string())?;
    if let Some(session)=session {
        let pid_number=session.pid;
        result.running=true;
        result.pid=Some(pid_number);
        if let Some((cpu,memory,uptime))=sampler.sample(&id,pid_number){
            let still_running=crate::runtime::observe_process(&app,&id,Some(session))?.is_some();
            if still_running {
                result.cpu_percent=cpu;
                result.memory_bytes=Some(memory);
                result.uptime_seconds=Some(uptime);
            }else{
                result.running=false;
                result.pid=None;
                sampler.forget(&id);
            }
        }else{sampler.forget(&id);}
    }else{sampler.forget(&id);}
    Ok(result)
}

#[cfg(test)] mod tests {
    use super::*;
    #[test] fn sampler_is_empty_until_a_managed_pid_is_requested(){
        let mut sampler=MetricsSampler::new();
        assert!(sampler.last_sample.is_empty());
        sampler.forget("nonexistent");
        assert!(sampler.last_sample.is_empty());
    }
    #[test] fn reads_the_current_process_without_scanning_unrelated_pids(){
        let mut sampler=MetricsSampler::new();
        let pid=std::process::id();
        let first=sampler.sample("test-process",pid).expect("current process should be visible");
        assert_eq!(first.0,None,"first CPU sample has no baseline");
        let second=sampler.sample("test-process",pid).expect("process is still alive");
        assert!(second.0.is_some(),"second CPU sample should be available");
        assert!(second.1>0,"current process should have resident memory");
    }
    #[test] fn milliseconds_are_unix_based(){assert!(now_ms()>1_700_000_000_000);}
}
