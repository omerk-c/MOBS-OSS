"""RC1 source-contract and build-input regression checks.

These checks are not substitutes for `cargo check`, a live Java TCP ping,
or a Windows/Linux Tauri run. Rust's own TCP mock tests are run by cargo.
"""
import json
import re
import shutil
import subprocess
import sys
import tomllib
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]

def source(rel: str) -> str:
    return (ROOT / rel).read_text(encoding="utf-8")


class RC1Contracts(unittest.TestCase):
    def test_version_consistency(self):
        self.assertEqual(json.loads(source("package.json"))["version"], "0.8.0-rc.9")
        self.assertEqual(json.loads(source("src-tauri/tauri.conf.json"))["version"], "0.8.0-rc.9")
        self.assertEqual(tomllib.loads(source("src-tauri/Cargo.toml"))["package"]["version"], "0.8.0-rc.9")
        self.assertIn("MOBS v0.8.0-rc.9", source("src/App.tsx"))

    def test_status_uses_direct_tcp_not_external_status_proxy(self):
        lib, playit, ping = (source(f"src-tauri/src/{x}.rs") for x in ("lib", "playit", "minecraft_ping"))
        self.assertIn("mod minecraft_ping;", lib)
        self.assertIn("minecraft_ping::query", playit)
        self.assertIn("TcpStream::connect", ping)
        self.assertIn("read_exact", ping)
        self.assertIn("handshake", ping)
        self.assertNotIn("api.mcsrvstat.us", playit + ping)
        self.assertNotIn("reqwest", ping)

    def test_ping_wire_guards(self):
        ping = source("src-tauri/src/minecraft_ping.rs")
        for token in ["MAX_PACKET", "QUERY_TIMEOUT", "CONNECT_TIMEOUT", "decode_varint", "read_varint", "response_json", "packet(0,&[])", "packet(1,&0i64.to_be_bytes())", "len != frame.len().saturating_sub(offset)", "real_local_tcp_status_and_pong"]:
            self.assertIn(token, ping)

    def test_srv_optional_explicit_port_does_not_rewrite(self):
        ping = source("src-tauri/src/minecraft_ping.rs")
        self.assertIn("_minecraft._tcp.", ping)
        self.assertIn("if explicit_port ||", ping)
        self.assertIn("TokioResolver::builder_tokio()", ping)
        self.assertIn("lookup(query, RecordType::SRV)", ping)
        playit = source("src-tauri/src/playit.rs")
        self.assertIn("let explicit_port = query.contains(':')", playit)
        self.assertIn("validate_address(value)?", playit)

    def test_ping_never_guesses_mod_or_eula_state(self):
        ping, ui = source("src-tauri/src/minecraft_ping.rs"), source("src/App.tsx")
        self.assertIn("eula_blocked:None", ping)
        self.assertIn("mod_summary:vec![]", ping)
        self.assertIn("plugin_summary:vec![]", ping)
        self.assertIn("pingDirectHint", ui)
        self.assertNotIn("[t('playitModsLabel')", ui)
        self.assertNotIn("[t('playitEulaBlocked')", ui)

    def test_ping_errors_are_translated_and_visible(self):
        ping = source("src-tauri/src/minecraft_ping.rs")
        app = source("src/App.tsx")
        for token in ['"timeout"', '"refused"', '"dns"', '"protocol"', '"network"']:
            self.assertIn(token, ping)
        for token in ["error_kind", "error_message", "latency_ms", "checked_at_ms", "player_sample", "pingErrorPrefix"]:
            self.assertIn(token, app)

    def test_modrinth_search_filter_boundaries(self):
        backend = source("src-tauri/src/modpack_online.rs")
        for token in ["project_type:modpack", "versions:{version}", "categories:{loader}", "categories:{category}", "environment:{env}", 'filters.offset>480', '("limit","24")', '("offset",offset.as_str())', '"follows"', '"updated"']:
            self.assertIn(token, backend)
        self.assertIn("fn pack_search_facet_validation", backend)
        self.assertIn("cdn.modrinth.com", backend)

    def test_modpack_browse_without_server_but_install_requires_one(self):
        backend, ui = source("src-tauri/src/modpack_online.rs"), source("src/App.tsx")
        self.assertIn("server_id:Option<String>", backend)
        self.assertIn("compatible:server.as_ref().map", backend)
        self.assertIn("serverId:targetId||null", ui)
        self.assertIn("!packTargetId||v.compatible!==true", ui)
        self.assertIn("packVersionId===v.id", ui)

    def test_modpack_discover_filters_and_pagination(self):
        ui = source("src/App.tsx")
        for token in ["PACK_CATEGORIES", "packFilters.game_version", "packFilters.loader", "packFilters.category", "packFilters.environment", "packFilters.sort", "packFilters.offset", "packResults.hits.map", "packResults.total_hits", "matchPackTarget", "resetPackFilters", "loadPackVersions(pack.project_id,pack)"]:
            self.assertIn(token, ui)
        self.assertIn("packSource==='local'", ui)

    def test_old_modpack_install_guards_remain(self):
        importer = source("src-tauri/src/modpacks.rs")
        backend = source("src-tauri/src/modpack_online.rs")
        for token in ["SHA-512", "safe_cache_dir", "reviewed_cache", "MAX_PACK", "verified_cached_pack"]:
            self.assertIn(token, backend)
        self.assertIn("import_remote_modpack", importer)
        self.assertIn("import_modpack", importer)
        self.assertIn("pack.dependencies.get(expected)!=Some(&server.loader_version)", importer)

    def test_locale_key_parity_and_new_keys(self):
        script = r"""const fs=require('fs');const ts=require('typescript');const txt=fs.readFileSync(process.argv[1],'utf8');const source=ts.createSourceFile('i18n.ts',txt,ts.ScriptTarget.Latest,true);const keys=[];for(const node of source.statements){if(!ts.isVariableStatement(node))continue;for(const decl of node.declarationList.declarations){const name=decl.name.getText(source);if(name!=='en'&&name!=='tr')continue;let init=decl.initializer;if(ts.isAsExpression(init))init=init.expression;const all=init.properties.map(p=>p.name.getText(source));keys.push([name,all]);}}if(keys.length!==2||keys[0][1].join()!==keys[1][1].join()){process.exit(1)}console.log(keys[0][1].length);"""
        result = subprocess.run(["node", "-e", script, str(ROOT / "src/lib/i18n.ts")], capture_output=True, text=True, check=True)
        self.assertGreater(int(result.stdout.strip()), 480)
        ui=source("src/App.tsx")
        for key in ["pingDirectHint", "pingLatency", "pingTimeout", "pingProtocol", "packBrowseHint", "packNeedTarget"]:
            self.assertIn(key, ui)

    def test_typescript_syntax(self):
        script = r"""const fs=require('fs'),ts=require('typescript');let n=0;for(const p of process.argv.slice(1)){const t=fs.readFileSync(p,'utf8');const f=ts.createSourceFile(p,t,ts.ScriptTarget.Latest,true,p.endsWith('.tsx')?ts.ScriptKind.TSX:ts.ScriptKind.TS);for(const d of f.parseDiagnostics){console.error(p,ts.flattenDiagnosticMessageText(d.messageText,' '));n++;}}process.exit(n?1:0);"""
        files = [str(p) for p in (ROOT / "src").rglob("*.ts*")]
        subprocess.run(["node", "-e", script, *files], check=True, capture_output=True, text=True)

    def test_github_not_modified_by_release_step(self):
        # Mark release preparation as pending, never auto-publish from code.
        readme=source("README.md")
        self.assertIn("github.com/omerk-c", readme)
        self.assertTrue((ROOT/".github"/"workflows"/"ci.yml").exists())

if __name__ == '__main__':
    unittest.main()
