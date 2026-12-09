"""Own a Linux developer proof's deadline, process group, log and outcome receipt."""
import argparse
import json
import os
from pathlib import Path
import signal
import subprocess
import sys


def run(output, command, seconds):
    if sys.platform != "linux":
        raise ValueError("Bounded developer proofs require Linux")
    if not output.is_absolute() or not command or not 0.05 <= seconds <= 300:
        raise ValueError("Choose fresh absolute output, an explicit command and deadline up to300s")
    output.mkdir(parents=True, exist_ok=False)
    status = dict(status="running", deadline_seconds=seconds, deadline_exceeded=False,
                  exit_code=None, command=command, model_or_owner_data_accessed_by_supervisor=False)
    receipt = output / "job-status.json"
    receipt.write_text(json.dumps(status, indent=2) + "\n", encoding="utf-8")
    process = None
    try:
        with (output / "process.log").open("xb") as log:
            process = subprocess.Popen(command, stdout=log, stderr=subprocess.STDOUT,
                                       start_new_session=True)
            try:
                status["exit_code"] = process.wait(timeout=seconds)
            except subprocess.TimeoutExpired:
                # This is our new child session, still unreaped: kill its whole
                # group so native compiler/probe children cannot outlive the proof.
                try:
                    os.killpg(process.pid, signal.SIGKILL)
                except ProcessLookupError:
                    pass  # It exited between the deadline and our signal.
                process.wait()
                status["deadline_exceeded"] = True
                status["exit_code"] = 124
            status["status"] = "passed" if status["exit_code"] == 0 else "failed"
    except Exception as error:
        status["status"], status["error"] = "failed", str(error)
        if process is not None and process.returncode is None:
            try:
                os.killpg(process.pid, signal.SIGKILL)
            except ProcessLookupError:
                pass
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
    parser.add_argument("command", nargs=argparse.REMAINDER)
    args = parser.parse_args()
    command = args.command[1:] if args.command[:1] == ["--"] else args.command
    return run(args.output, command, args.seconds)


if __name__ == "__main__":
    sys.exit(main())
