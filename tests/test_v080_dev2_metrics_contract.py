"""v0.8.0-dev.2 performance instrumentation source contracts.

Native cargo and browser tests remain required; these checks prevent wiring regressions.
"""
from pathlib import Path
import json
import re
import unittest

ROOT=Path(__file__).resolve().parents[1]
def read(rel): return (ROOT/rel).read_text(encoding='utf-8')

class Dev2MetricsContracts(unittest.TestCase):
    def test_version_numbers_are_consistent(self):
        for file in ['package.json','src-tauri/tauri.conf.json']:
            self.assertEqual(json.loads(read(file))['version'],'0.8.0-rc.9')
        self.assertIn('version = "0.8.0-rc.9"',read('src-tauri/Cargo.toml'))
        self.assertIn('MOBS v0.8.0-rc.9',read('src/App.tsx'))

    def test_registers_process_metrics_and_handles_test_appstate(self):
        lib=read('src-tauri/src/lib.rs')
        self.assertIn('mod metrics;',lib)
        self.assertIn('metrics::server_metrics',lib)
        self.assertIn('metrics:Mutex<metrics::MetricsSampler>',lib)
        self.assertIn('metrics:Mutex::new(metrics::MetricsSampler::new())',lib)
        self.assertIn('metrics:std::sync::Mutex::new(crate::metrics::MetricsSampler::new())',read('src-tauri/src/backups.rs'))
        self.assertIn('sysinfo = "=0.33.1"',read('src-tauri/Cargo.toml'))

    def test_metrics_only_monitors_managed_child_and_validates_server(self):
        metrics=read('src-tauri/src/metrics.rs')
        for token in ["storage::get(",'observe_process(&app,&id,None)',
                      'observe_process(&app,&id,Some(session))', 'session.pid', 'pid_number', 'ProcessesToUpdate::Some(&[pid])',
                      'cpu_percent:Option<f32>', 'memory_bytes:Option<u64>',
                      'uptime_seconds:Option<u64>', 'sampled_at_ms:u64',
                      'process.memory()', 'process.run_time()', 'process.cpu_usage()']:
            self.assertIn(token,metrics,token)
        self.assertNotIn('Command::new(',metrics)
        self.assertNotIn('sh -c',metrics)
        self.assertNotIn('ProcessesToUpdate::All',metrics)

    def test_ui_polls_only_when_performance_tab_is_active_and_bounds_history(self):
        app=read('src/App.tsx')
        for token in ["serverTab!=='performance'", "call<ServerMetrics>('server_metrics'",'setInterval(()=>void poll(),2000)',
                      'window.clearInterval(timer)', '.slice(-30)', 'serverMetrics.cpu_percent',
                      'serverMetrics.memory_bytes', 'serverMetrics.uptime_seconds','serverMetrics.pid',
                      'MetricTrend', 'kind="cpu"']:
            self.assertIn(token,app,token)
        self.assertIn("'performance'|'files'|'players'|'config'",app)

    def test_translations_for_both_languages(self):
        i18n=read('src/lib/i18n.ts')
        for key in ['performance','performanceTitle','metricsCpu','metricsRam','metricsUptime',
                    'metricsPid','metricsAutoRefresh','metricsCpuHint','metricsRamHint','metricsWarmup','metricsNotes']:
            self.assertEqual(len(re.findall(r'\b'+re.escape(key)+r':',i18n)),2,key)

if __name__=='__main__':unittest.main()
