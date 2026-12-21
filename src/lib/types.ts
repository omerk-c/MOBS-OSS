export type ServerSoftware = 'fabric'|'forge'|'neoforge'|'quilt'|'vanilla'|'paper'|'spigot'|'purpur'|'velocity';
export type Page = 'dashboard'|'servers'|'create'|'mods'|'plugins'|'modpacks'|'downloads'|'backups'|'playit'|'settings'|'about';
export interface Server {
  id:string; name:string; folder:string; game_version:string; loader:ServerSoftware;
  loader_version:string; java_path:string; memory_mb:number; launch_kind:string; launch_target:string;
}
export interface ServerLaunchArguments {server_id:string;jvm_args:string;server_args:string}
export interface VelocityBackend {name:string;address:string}
export interface VelocityConfig {
  server_id:string;initialized:boolean;fingerprint:string;bind:string;forwarding_mode:string;
  backends:VelocityBackend[];try_order:string[];
}
export interface Settings {
  server_directory:string; download_directory:string; java_path:string; memory_mb:number;
  theme:string; language:string; notify:boolean; download_behavior:string; playit_executable:string; skipped_update_tag:string;
}
export interface GameVersion {id:string; type:'release'|'snapshot'; url:string}
export interface GameVersions {versions:GameVersion[];cached:boolean}
export interface LoaderVersion {version:string;stable:boolean}
export interface JavaRuntime {path:string;major:number;version:string}
export interface JavaCompatibility {
  server_id:string;game_version:string;java_path:string;required_major:number|null;found_major:number|null;
  detected_version:string|null;source:'mojang'|'cached'|'historical'|'velocity'|'unknown';status:'compatible'|'missing'|'too_old'|'unknown';detail:string;
}
export interface ServerExitReport {
  server_id:string;pid:number;exit_code:number|null;unexpected:boolean;reason:'memory'|'port'|'java'|'permission'|'unknown';timestamp_ms:number;
}
export interface TaskProgress {id:string;step:string;received:number;total:number|null;message:string}
/** CPU percentage is per process across all cores, so values above 100 are valid. */
export interface ServerMetrics {
  server_id:string; running:boolean; pid:number|null; cpu_percent:number|null;
  memory_bytes:number|null; uptime_seconds:number|null; sampled_at_ms:number;
}
export interface ConsoleLine {id:string;line:string;stream:string;sequence:number;timestamp_ms:number}
export interface ModHit {project_id:string;title:string;description:string;icon_url:string|null;categories:string[];downloads:number;follows:number}
export interface SearchFilters {query:string;game_version:string|null;loader:string|null;category:string|null;environment:string|null;sort:string;offset:number}
export interface ModSearchResults {hits:ModHit[];total_hits:number}
export interface ModVersion {
  id:string; project_id?:string;version_number:string;version_type?:string;
  files:{filename:string;url:string;primary?:boolean;hashes?:Record<string,string>}[];
  dependencies:{version_id?:string|null;project_id:string|null;dependency_type:string}[];
  game_versions:string[];loaders:string[];
}
export interface PlannedMod {project_id:string;version_id:string;title:string;version_number:string;filename:string;required_by:string;already_installed:boolean}
export interface ModPlan {server_id:string;game_version:string;loader:string;mods:PlannedMod[];warnings:string[]}
export interface PluginHit {project_id:string;title:string;description:string;icon_url:string|null;categories:string[];downloads:number;follows:number}
export interface PluginVersion {
  id:string;project_id?:string|null;version_number:string;version_type:string;game_versions:string[];loaders:string[];
  files:{filename:string;url:string;primary:boolean;hashes:Record<string,string>}[];
  dependencies:{project_id:string|null;version_id:string|null;dependency_type:string}[];
}
export interface PluginPlan {
  server_id:string;project_id:string;version_id:string;version_number:string;filename:string;
  operation:'install'|'update'|'already_installed';previous_filename:string|null;previous_version:string|null;
  dependencies:string[];warnings:string[];fingerprint:string;
}
export interface InstalledPlugin {filename:string;enabled:boolean;managed:boolean;project_id:string|null;version_id:string|null;version_number:string|null}
export interface PluginUpdate {project_id:string;filename:string;current_version:string;available_version:string;version_id:string}
export interface PackPreview {name:string;version_id:string;server_id:string;fingerprint:string;files:string[];config_files:string[];skipped:string[];optional_files:string[];conflicts:string[]}
export interface PackProject {project_id:string;slug:string;title:string;description:string;icon_url:string|null;downloads:number;follows:number;categories:string[]}
export interface PackSearchResults {hits:PackProject[];total_hits:number}
export interface PackVersionInfo {id:string;name:string;version_number:string;version_type:string;compatible:boolean|null;game_versions:string[];loaders:string[]}
export interface RemovedServer {archived_path:string|null}
export interface ArchivedServer {id:string; name:string; original_path:string; archived_path:string; archived_at:string}
export type Properties=Record<string,string>;

export interface LaunchCandidate {kind:'jar'|'args';target:string;loader_hint:'fabric'|'forge'}
export interface ImportPreview {folder:string;has_properties:boolean;eula_accepted:boolean;candidates:LaunchCandidate[]}
export interface ImportServerInput {folder:string;name:string;game_version:string;loader:'fabric'|'forge';loader_version:string;java_path:string;memory_mb:number;launch_kind:string;launch_target:string}
export interface BackupRecord {id:string;server_id:string;server_name:string;created_at:number;archive_path:string;size_bytes:number;file_count:number;sha256:string}
export interface BackupPolicy {server_id:string;interval_minutes:number;keep_last:number;backup_on_stop:boolean}
export interface BackupStatus {
  server_id:string;last_attempt_at:number|null;last_success_at:number|null;
  last_result:'idle'|'success'|'error'|'skipped_running'|'skipped_busy';
  last_trigger:string;last_error:string|null;next_due_at:number|null;
}
export interface MirrorPolicy {server_id:string;folder:string;auto_export:boolean;last_export_path:string|null;last_error:string|null}
export interface ExternalBackupPreview {file_path:string;server_name:string;game_version:string;loader:string;file_count:number;sha256:string}

export interface PlayitServerLink {server_id:string;local_port:number|null;public_address:string;online_mode:boolean|null;whitelist:boolean|null}
export interface PlayitAutoPolicy {server_id:string;auto_start:boolean;auto_stop:boolean;supported:boolean}
export interface PlayitAutoReport {server_id:string;last_event:string;started_by_mobs:boolean}
export interface PlayitAgentStatus {
  available:boolean;state:'checked'|'unavailable'|'requested';message:string;
  control_mode:string;detected_service:string;status_command:string;start_command:string;stop_command:string;restart_command:string;log_command:string;cli_version:string;
}
export interface PlayitAgentLogTail {available:boolean;mode:string;command:string;message:string;lines:string[]}
export interface PlayitPublicStatus {
  source:string;queried_address:string;online:boolean;host:string;port:number;icon_data_url:string|null;motd_lines:string[];version_text:string;
  players_online:number|null;players_max:number|null;protocol_version:number|null;software:string;eula_blocked:boolean|null;srv_record:string;plugin_summary:string[];mod_summary:string[];
  latency_ms:number|null;checked_at_ms:number;error_kind:string|null;error_message:string|null;player_sample:string[];
}


/** All paths in the file manager are relative to the selected managed server folder. */
export interface ServerFileEntry {name:string;relative_path:string;is_dir:boolean;is_symlink:boolean;size_bytes:number|null;editable:boolean}
export interface ServerFileSearchResults {entries:ServerFileEntry[];truncated:boolean;scanned_count:number}
export interface ServerDirectoryListing {relative_path:string;entries:ServerFileEntry[];truncated:boolean}
export interface ServerTextDocument {relative_path:string;content:string;sha256:string;size_bytes:number;editable:boolean}
export interface ServerFileSaveResult {sha256:string;backup_path:string;size_bytes:number}
export interface ServerFileOperationResult {relative_path:string;trash_path:string|null}

/** Online players are reported only after a successful vanilla `list` response. */
export interface OnlinePlayerSnapshot {online_players:string[];online_count:number;max_players:number;updated_at_ms:number}
export interface PlayerRecord {name:string;uuid:string}
export interface PlayerOverview {
  server_id:string;running:boolean;online:OnlinePlayerSnapshot|null;
  whitelist_enabled:boolean|null;whitelisted:PlayerRecord[];operators:PlayerRecord[];
}
export type PlayerAction = 'whitelist_add'|'whitelist_remove'|'whitelist_enable'|'whitelist_disable'|'op_grant'|'op_revoke'|'kick';

/** GitHub Releases discovery. Installer is a separate, opt-in Rust-only command. */
export interface UpdateInstallReadiness {
  enabled:boolean;reason:string;channel:'public'|'private';running_servers:number;
}
export interface UpdateInstallProgress {
  stage:'checking'|'downloading'|'backing_up'|'installing'|'installed';received:number;total:number|null;message:string;
}
/** Verified pre-update recovery snapshots; read-only metadata is exposed to UI. */
export interface UpdateRecoveryPoint {
  id:string;from_version:string;target_version:string;created_unix_ms:number;
  directory:string;verified:boolean;detail:string;previous_appimage_saved:boolean;
}
export interface UpdateCheck {
  status:'available'|'current'|'unavailable'|'disabled';
  channel:'public'|'private';current_version:string;latest_version:string|null;
  release_tag:string|null;release_url:string|null;notes:string|null;message:string;skipped:boolean;
}
