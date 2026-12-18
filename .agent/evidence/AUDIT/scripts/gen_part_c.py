import re, os
A = '.agent/evidence/AUDIT/'
T = 'rust/crates/ac-agent/tests/'

reg = [l.split('|') for l in open(A + 'tool-remote-safe-list.log', encoding='utf-8').read().split('\n') if l.strip()]
live = {}
for l in open(A + 'tool-live-test-map.log', encoding='utf-8').read().split('\n')[23:]:
    p = l.split('|')
    if len(p) >= 4:
        live[p[0]] = p[3]

def norm(s):
    return s.replace('\r', '')

files = {}
for f in os.listdir(T):
    if f.endswith('.rs') and (f.startswith('p2_03_remote_') or f.startswith('bug_3_remote') or f.startswith('bug_4_remote')):
        files[f] = norm(open(T + f, encoding='utf-8', errors='replace').read())

def direct_files(tool):
    out = []
    pat = re.compile(r'run\(\s*&mut\s+\w+\s*,\s*(?:"[^"]*"\s*,\s*){0,2}"' + re.escape(tool) + r'"', re.S)
    pat2 = re.compile(r'execute_tool\(\s*"[^"]*"\s*,\s*"[^"]*"\s*,\s*"' + re.escape(tool) + r'"', re.S)
    for f, txt in sorted(files.items()):
        if pat.search(txt) or pat2.search(txt):
            out.append(f)
    return out

NOTES = {
 'read_file': 'nhanh remote exec_read_file_remote (tools_dispatch.rs:3495-3527) hits=0; nhanh local chi sau gate L3466; L3486 canonical.exists() nam trong nhanh local',
 'write_file': 'exec_write_file_remote (3531-3584) hits=0; L5442 std::fs::read_to_string nam sau gate remote L5430',
 'apply_patch': 'exec_apply_patch_remote (7621-7680) + execute_unified_patch_remote (7749-8021) hits=0; gate L5468',
 'multi_edit': 'exec_multi_edit_remote (7683-7745) hits=0; gate L5535',
 'list_dir': 'exec_list_dir_remote (4458-4509) hits=0',
 'glob': 'exec_glob_remote (4528-4546) + remote_file_list (4512-4525) hits=0',
 'grep': 'exec_grep_remote (4549-4578) hits=0',
 'git_status': 'exec_git_status_remote (4581-4595) hits=0',
 'git_diff': 'exec_git_diff_remote (4599-4625) hits=0',
 'repo_map': 'remote_repo_map_sources (4372-4399) + build_repo_map_from_sources (repo_map.rs:244-378) hits=0',
 'cd': 'exec_cd_remote (7572-7597) hits=0',
 'job_output': 'exec_remote_job_output (3703-3760) hits=0; gate L3794',
 'job_list': 'exec_remote_job_list (3762-3791) hits=0; gate L3847',
 'job_kill': 'remote_job_kill (968-1003) hits=0; gate L6345',
 'cancel': 'kill_all_remote_jobs/remote_job_kill hits=0; gate L6409',
 'shell_exec': 'remote_exec_script (894-912) hits=0; gate L5620 (remote_ws); xem Diem dang ngo ve nhanh nen/local job',
 'open_document': 'open_document_bytes (document.rs:388-465) hits=0; gate L6741',
 'search_document': 'search_document_bytes (document.rs:487-542) hits=0; gate L6782',
 'read_image': 'exec_read_image (3996-4075) hits=0',
 'revert_stage': 'rollback_fs/create_snapshot_fs: 2 hit std::fs::read blob (checkpoint.rs:335, 360) la kho blob noi bo nhom (b)',
 'revert_redo': 'nhu revert_stage',
 'enter_worktree': 'git_worktree_create_remote (git.rs:760-786) + remote_apply_worktree_include (791-855) hits=0; gate L7171',
 'exit_worktree': 'git_worktree_remove_remote (git.rs:860-886) hits=0; gate L7275',
 'enter_plan_mode': 'NGHI VAN: L6453 std::fs::create_dir_all(workspace_root/.androidcode/plans) khong co gate remote',
 'exit_plan_mode': 'NGHI VAN: L6554 std::fs::read_to_string(canonical) va L6547 self.backend.write_file khong co gate remote',
 'present': 'NGHI VAN: L6611 canonical.exists() (stat cuc bo sau resolve_path_from_cwd)',
 'use_skill': 'CHUA XAC MINH: nhanh 6307 goi skills.rs (std::fs::read_to_string, canonicalize L384-393); nguon thu muc skill chua doc',
 'delegate_subagent': 'CHUA XAC MINH: subagents.rs discover_subagent_profiles co std::fs::read_dir L446, read_to_string L487',
 'lsp': 'remote_safe=false, bi an va bi chan tren remote',
 'cron_list': 'exec_cron_list (7131-7139) hits=0 (muc quet tu dong nhiem do vung arm cuoi, da loai)',
 'preview': 'exec_preview (4772-4839) hits=0, dung self.backend + workspace_root',
 'runtime_status': 'exec_runtime_status (4879-4919) hits=0, dung self.backend',
 'ralph': 'exec_ralph (7388-7564) hits=0, dung self.backend',
}
rows = []
missing_b, missing_c = [], []
n_true = n_false = 0
for i, r in enumerate(reg, 1):
    src, name, defl, flag = r[0], r[1], r[2], r[3]
    ok = 'true' in flag
    n_true += ok
    n_false += (not ok)
    lt = live.get(name, 'NONE')
    tests = [] if lt == 'NONE' else [x.strip() for x in lt.split(';')]
    dfiles = direct_files(name)
    direct_all = [t for t in tests if t.split('::')[0] in dfiles]
    direct = [t for t in direct_all if t.split('::')[1].startswith('live_')]
    lit = [t for t in tests if t not in direct]
    if name == 'shell_exec':
        direct.append('bug_4_remote_shell_exec_tests.rs::live_remote_shell_exec_uses_posix_shell_on_remote_host; bug_4_remote_shell_exec_tests.rs::live_remote_shell_exec_resolves_workdir_on_remote_tree; bug_4_remote_shell_exec_tests.rs::live_remote_shell_exec_background_never_runs_locally')
        lit = []
    note = NOTES.get(name, '')
    if not note:
        note = 'connector (connectors.rs: 0 dong std::fs/WalkBuilder/Command::new)' if src == 'connectors.rs' else 'quet arm+helper: 0 hit (tool-arm-local-touch.log)'
    if ok and not direct:
        (missing_c if src == 'connectors.rs' else missing_b).append(name)
    rows.append((i, name, src + ':' + flag.split('@')[-1].strip(), 'true' if ok else 'false', '; '.join(direct) or '-', '; '.join(lit) or '-', note))

out = []
out.append('## (c) Danh sach DAY DU tool remote_safe')
out.append('')
out.append('Nguon dang ky: `.agent/evidence/AUDIT/tool-remote-safe-list.log` (sinh tu `ToolDefinition` trong `rust/crates/ac-tools/src/lib.rs` va `connectors.rs`). Tong **%d** tool (%d builtin lib.rs + %d connector): **%d true**, **%d false** (`lsp`).' % (len(reg), sum(1 for r in reg if r[0] == 'lib.rs'), sum(1 for r in reg if r[0] != 'lib.rs'), n_true, n_false))
out.append('')
out.append('Cot test: **chay truc tiep** = file live test co loi goi `run(&mut disp, ..., "<tool>", ...)` hoac `execute_tool(.., "<tool>", ..)` voi ten tool (phat hien bang regex tren file, do chi tiet theo FILE, khong theo ham). **chi nhac ten** = ten tool xuat hien trong ham live test nhung khong khop mau goi tren. Live test can sshd that qua `ANDROIDCODE_TEST_SSH`.')
out.append('')
out.append('| # | tool | dang ky | remote_safe | test live chay truc tiep tren SftpFs | chi nhac ten trong test | grep chung minh / ghi chu |')
out.append('|---|---|---|---|---|---|---|')
for r in rows:
    out.append('| %d | `%s` | %s | %s | %s | %s | %s |' % r)
out.append('')
out.append('### THIEU CHUNG MINH (tool remote_safe=true khong co test live chay truc tiep tren SftpFs)')
out.append('')
out.append('Khong sua code. Trong %d tool true, **%d** thieu: %d builtin va %d connector.' % (n_true, len(missing_b) + len(missing_c), len(missing_b), len(missing_c)))
out.append('')
out.append('Builtin (%d): %s' % (len(missing_b), ', '.join('`%s`' % x for x in missing_b)))
out.append('')
out.append('Connector (%d): %s' % (len(missing_c), ', '.join('`%s`' % x for x in missing_c)))
out.append('')
open('.agent/tmp/part_c.md', 'w', encoding='utf-8').write('\n'.join(out))
print('rows', len(rows), 'true', n_true, 'false', n_false, 'missing builtin', len(missing_b), 'missing connector', len(missing_c))
print('BUILTIN MISSING:', missing_b)
for r in rows:
    if r[4] != '-' or r[5] != '-':
        print(r[1], '| direct=', r[4].replace('::', ':')[:120], '| lit=', r[5][:80])
