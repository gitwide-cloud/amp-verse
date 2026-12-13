"""Own a Linux developer proof's deadline, process group, log and outcome receipt."""
import argparse
import json
import os
from pathlib import Path
import signal
import subprocess
import sys
import threading


def run(output, command, seconds, *, native_build=False):
    if sys.platform != "linux":
        raise ValueError("Bounded developer proofs require Linux")
    ceiling = 900 if native_build else 300
    if not output.is_absolute() or not command or not 0.05 <= seconds <= ceiling:
        raise ValueError(f"Choose fresh absolute output, an explicit command and deadline up to{ceiling}s")
    output.mkdir(parents=True, exist_ok=False)
    status = dict(status="running", deadline_seconds=seconds, deadline_exceeded=False,
                  deadline_scope="native-build" if native_build else "analysis",
                  exit_code=None, command=command, model_or_owner_data_accessed_by_supervisor=False)
    receipt = output / "job-status.json"
    receipt.write_text(json.dumps(status, indent=2) + "\n", encoding="utf-8")
    process = None
    observer = None
    try:
        with (output / "process.log").open("xb") as log:
            process = subprocess.Popen(command, stdout=log, stderr=subprocess.STDOUT,
                                       start_new_session=True)
            observed = threading.Event()
            observation_errors = []

            def observe_exit():
                try:
                    # Keep the worker unreaped, reserving its PID/PGID until
                    # group cleanup. No reused unrelated group can be signalled.
                    os.waitid(os.P_PID, process.pid, os.WEXITED | os.WNOWAIT)
                except OSError as error:
                    observation_errors.append(error)
                finally:
                    observed.set()

            observer = threading.Thread(target=observe_exit, daemon=True)
            observer.start()
            status["deadline_exceeded"] = not observed.wait(seconds)
            # Also clean descendants when a worker exits early (e.g. compiler
            # driver timeout). Its unreaped PID still owns this group identity.
            try:
                os.killpg(process.pid, signal.SIGKILL)
            except ProcessLookupError:
                pass
            observer.join()
            if observation_errors:
                raise observation_errors[0]
            actual_exit = process.wait()
            status["exit_code"] = 124 if status["deadline_exceeded"] else actual_exit
            status["status"] = "passed" if status["exit_code"] == 0 else "failed"
    except Exception as error:
        status["status"], status["error"] = "failed", str(error)
        if process is not None and process.returncode is None:
            try:
                os.killpg(process.pid, signal.SIGKILL)
            except ProcessLookupError:
                pass
            if observer is not None:
                observer.join()
            process.wait()
        raise
    finally:
        # Replace only the running receipt in this newly owned directory.
        pending = output / "job-status.next.json"
        with pending.open("x", encoding="utf-8") as stream:
            stream.write(json.dumps(status, indent=2) + "\n")
        pending.replace(receipt)
    return status["exit_code"]


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--output", type=Path, required=True)
    parser.add_argument("--seconds", type=float, default=300)
    parser.add_argument("--native-build", action="store_true",
                        help="Explicit native compiler budget up to900s; ordinary proofs stay capped at300s")
    parser.add_argument("command", nargs=argparse.REMAINDER)
    args = parser.parse_args()
    command = args.command[1:] if args.command[:1] == ["--"] else args.command
    return run(args.output, command, args.seconds, native_build=args.native_build)


if __name__ == "__main__":
    sys.exit(main())
