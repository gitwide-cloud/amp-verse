"""Run independent Library contracts and propagate every failure on all platforms."""
import subprocess,sys
SERVER=[('amp-cast',name) for name in ['ingestion::tests','catalog::tests','library_events::tests','library_peers::tests','ingest_analysis::tests','analysis_worker::tests','player_control::tests::library_analysis']]
DESKTOP=[('amp-player',name) for name in ['library_','remote_devices::tests','remote_subscription::tests','control::tests::source_events']]
if len(sys.argv)!=2 or sys.argv[1] not in ('server','desktop'):raise SystemExit('Choose server or desktop')
failures=[]
for package,contract in SERVER if sys.argv[1]=='server' else DESKTOP:
    print(f'::group::{package} {contract}',flush=True)
    result=subprocess.run(['cargo','test','--locked','-p',package,contract])
    print('::endgroup::',flush=True)
    if result.returncode:failures.append(f'{package} {contract}: exit {result.returncode}')
if failures:
    for failure in failures:print('::error::'+failure,flush=True)
    raise SystemExit(1)
