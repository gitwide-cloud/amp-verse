"""Run independent Library contracts and propagate every failure on all platforms."""
import subprocess,sys
from pathlib import Path
SERVER=[('amp-cast',name) for name in ['ingestion::tests','catalog::tests','library_events::tests','library_peers::tests','ingest_analysis::tests','analysis_worker::tests','status_events::tests','google_cast::tests','catalog_reload::tests','player_control::tests::library_analysis']]
DESKTOP=[('amp-player',name) for name in ['library_','saved_servers::tests','cast_events::tests','cast::tests','cast::identity::publication_tests','remote_devices::tests','remote_access::tests','playlist_sync_secret::tests','remote_subscription::tests','control::tests::source_events']]
if len(sys.argv)!=2 or sys.argv[1] not in ('server','desktop','web'):raise SystemExit('Choose server, desktop or web')
if sys.argv[1]=='web':
    raise SystemExit(subprocess.run(['node','--test',*[str(p) for p in sorted(Path('apps/amp-cast/web').glob('*.test.cjs'))]]).returncode)
SERVER.append(('amp-core','library_commits::tests'))
failures=[]
for package,contract in SERVER if sys.argv[1]=='server' else DESKTOP:
    print(f'::group::{package} {contract}',flush=True)
    command=['cargo','test','--locked','-p',package]
    if package=='amp-core':command+=['--features','analysis']
    result=subprocess.run(command+[contract])
    print('::endgroup::',flush=True)
    if result.returncode:failures.append(f'{package} {contract}: exit {result.returncode}')
if failures:
    for failure in failures:print('::error::'+failure,flush=True)
    raise SystemExit(1)
