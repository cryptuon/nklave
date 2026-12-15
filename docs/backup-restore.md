# Backup, Restore and Disaster Recovery

This runbook covers backing up and restoring the state of an nklave signer, and
migrating a validator to or from nklave without ever signing below the last
recorded watermark.

For a slashing-protection signer, **losing or rolling back state is the dangerous
failure**. A signer that comes back with an older view of what it has already
signed can be tricked into a double proposal or a double vote. Treat every step
below as safety-critical: when in doubt, stop signing and restore a *newer*
state, never an older one.

See also [state-integrity.md](state-integrity.md) for how rollback is detected
and [operations.md](operations.md) for incident response.

## 1. What to back up

### State directory (`data_dir`, default `./data`)

| File | Purpose |
|------|---------|
| `decisions.log` | Append-only, hash-chained log of every signing decision. This is the authoritative record. |
| `checkpoint.json` | Latest checkpoint: sequence number, state hash, genesis validators root and per-validator watermarks. |
| `checkpoint.json.1` … `checkpoint.json.N` | Rotated checkpoints, newest first. `N` is `checkpoint_backup_count` (default `3`). |
| `decisions.log.<unix-timestamp>` | Rotated log segments, if log rotation is enabled. Include them if present. |

`data_dir` is set by `NKLAVE_DATA_DIR` or `[server] data_dir` in the config file
(see `crates/nklave-server/src/config.rs`). The server reads
`<data_dir>/checkpoint.json` and `<data_dir>/decisions.log` at startup
(`crates/nklave-server/src/main.rs`).

**Back up the whole directory, not just `checkpoint.json`.** The checkpoint is a
fast-forward optimisation; the decision log is what proves continuity. On
startup the server loads the checkpoint and then replays every log record after
`checkpoint.sequence` (`crates/nklave-storage/src/log.rs`).

### Key directory (`keys_dir`, default `./keys`) — handled separately

`keys_dir` holds EIP-2335 keystores encrypted with `NKLAVE_KEYSTORE_PASSWORD`.
It is **not** part of the state backup:

- Back keys up through your key ceremony / secret manager, not through the state
  backup job. A state backup is copied around far more often than a key backup
  should be.
- Never store the keystore password next to the keystores or in the same backup
  archive.
- In the Helm chart the keys live at `/data/keys` on the same PVC as the state
  (`deploy/helm/nklave/templates/statefulset.yaml`), so a volume snapshot of that
  PVC **does** contain key material. Encrypt those snapshots and restrict who
  can restore them.

### What not to back up

- `checkpoint.json.tmp` — a transient file from the atomic checkpoint write.
- Anything under `/tmp`.

## 2. How often

Two independent knobs, both in `crates/nklave-server/src/config.rs`:

| Setting | Env var | Default | Meaning |
|---------|---------|---------|---------|
| `[server] checkpoint_interval_secs` | `NKLAVE_CHECKPOINT_INTERVAL` | `300` | How often a checkpoint is written. `0` disables the scheduler. |
| `[server] checkpoint_backup_count` | `NKLAVE_CHECKPOINT_BACKUP_COUNT` | `3` | How many rotated checkpoints are kept. |

A checkpoint is also written on graceful shutdown (`create_shutdown_checkpoint`
in `crates/nklave-server/src/main.rs`), so a clean stop always leaves a fresh
`checkpoint.json`.

Recommended backup cadence:

- **State directory:** at least once per checkpoint interval, and always before
  an upgrade, a config change, a key reload or a host migration. With the
  defaults that is every 5 minutes; hourly is the practical minimum for a
  low-traffic signer.
- **Retention:** keep at least 7 daily and 4 weekly copies off-host, plus the
  most recent copy on a different failure domain from the signer.
- **Keys:** on change only, via the key ceremony process.

A backup older than the last signed duty is still useful, but only together with
an EIP-3076 interchange from a newer source — see section 5.

## 3. Taking a consistent snapshot

### 3.1 Stopped signer (preferred)

A stopped signer cannot write while you copy, so the copy is trivially
consistent.

```bash
# 1. Force a checkpoint, then stop the signer with SIGTERM (or Ctrl+C).
#    Graceful shutdown writes a final checkpoint and fsyncs the decision log.
curl -s -X POST http://127.0.0.1:9000/admin/checkpoint
# ... send SIGTERM to the nklave process and wait for it to exit ...

# 2. Archive the state directory.
tar -czf "nklave-data-$(date -u +%Y%m%dT%H%M%SZ).tar.gz" -C ./data .

# 3. Verify the archive contains the log and the checkpoint.
tar -tzf nklave-data-*.tar.gz | sort
# ./checkpoint.json
# ./checkpoint.json.1
# ./decisions.log

# 4. Restart the signer.
NKLAVE_KEYS_DIR=./keys NKLAVE_DATA_DIR=./data NKLAVE_KEYSTORE_PASSWORD=testpassword \
  cargo run -p nklave-server --bin nklave
```

### 3.2 Live signer (no downtime)

If you cannot stop the signer, copy in this order and accept that the copy is a
point-in-time view rather than an atomic one:

```bash
# 1. Copy the checkpoint and its rotations FIRST, then the decision log.
#    Copying the checkpoint first guarantees checkpoint.sequence <= the last
#    sequence in the log you pair it with, so the replay on restore has a
#    complete tail to work with.
cp ./data/checkpoint.json      /backup/checkpoint.json
cp ./data/checkpoint.json.*    /backup/ 2>/dev/null || true
cp ./data/decisions.log        /backup/decisions.log
cp ./data/decisions.log.*      /backup/ 2>/dev/null || true
```

Do not copy `checkpoint.json.tmp`. Do not copy the files in the opposite order:
a log that is newer than the checkpoint is fine (the replay reads the log's tail
past the checkpoint), but a checkpoint newer than the log it is paired with,
and a log truncated mid-record, are not.

A live copy is a fallback. Prefer 3.1 or 3.3 whenever you can.

### 3.3 Kubernetes: VolumeSnapshot of the StatefulSet PVC

The chart creates a `volumeClaimTemplate` named `data`, mounted at `/data`, with
`NKLAVE_DATA_DIR=/data` and `NKLAVE_KEYS_DIR=/data/keys`
(`deploy/helm/nklave/templates/statefulset.yaml`). The PVC for pod 0 is named
`data-<statefulset-name>-0`.

```bash
# Find the PVC.
kubectl -n nklave get pvc
# NAME                 STATUS   VOLUME   CAPACITY   ...
# data-nklave-0        Bound    pvc-...  10Gi       ...

# Check which snapshot classes are available.
kubectl get volumesnapshotclass
```

```yaml
# nklave-data-snapshot.yaml
apiVersion: snapshot.storage.k8s.io/v1
kind: VolumeSnapshot
metadata:
  name: nklave-data-20250101t000000z
  namespace: nklave
spec:
  volumeSnapshotClassName: csi-snapclass   # from `kubectl get volumesnapshotclass`
  source:
    persistentVolumeClaimName: data-nklave-0
```

```bash
kubectl apply -f nklave-data-snapshot.yaml
kubectl -n nklave wait --for=jsonpath='{.status.readyToUse}'=true \
  volumesnapshot/nklave-data-20250101t000000z --timeout=10m
```

A CSI snapshot is crash-consistent. That is acceptable here because the
checkpoint write is atomic (temp file + `rename` + directory fsync, see
`Checkpoint::save_atomic` in `crates/nklave-storage/src/checkpoint.rs`) and the
decision log is flushed on every append. If your storage class cannot snapshot,
scale the StatefulSet to zero first and use 3.1 against the mounted volume.

Remember that this snapshot contains `/data/keys` as well.

## 4. Restoring

### 4.1 Restore into the same host

```bash
# 1. Stop the signer and make sure it is not running.
#    Never restore underneath a live signer.

# 2. Move the current state aside instead of deleting it. It may be the newest
#    state you have, and you may need it for section 5.
mv ./data ./data.before-restore-$(date -u +%Y%m%dT%H%M%SZ)
mkdir -p ./data

# 3. Unpack the backup.
tar -xzf nklave-data-20250101T000000Z.tar.gz -C ./data

# 4. Sanity-check the checkpoint before starting.
python3 -m json.tool ./data/checkpoint.json > /dev/null && echo "checkpoint parses"
ls -l ./data

# 5. Start the signer and confirm the watermarks it loaded.
NKLAVE_KEYS_DIR=./keys NKLAVE_DATA_DIR=./data NKLAVE_KEYSTORE_PASSWORD=testpassword \
  cargo run -p nklave-server --bin nklave &
curl -s http://127.0.0.1:9000/upcheck
curl -s http://127.0.0.1:9000/admin/state
```

Compare the watermarks in `/admin/state` with the ones you expect from the
backup. If the server refuses to start or refuses signing with
`REFUSE_STATE_ROLLBACK`, stop and read [state-integrity.md](state-integrity.md)
and the incident response section of [operations.md](operations.md). Do not
delete the log to "fix" the refusal.

### 4.2 Restore in Kubernetes from a VolumeSnapshot

```bash
# 1. Stop the signer.
kubectl -n nklave scale statefulset/nklave --replicas=0
kubectl -n nklave wait --for=delete pod/nklave-0 --timeout=5m

# 2. Take a VolumeSnapshot of the current PVC before touching it, so you can go
#    back to the pre-restore state. A PVC's metadata.name is immutable, so the
#    old claim cannot be renamed; the snapshot is what keeps it recoverable.
kubectl -n nklave get pvc data-nklave-0 -o yaml > data-nklave-0.old.yaml
kubectl -n nklave apply -f - <<'YAML'
apiVersion: snapshot.storage.k8s.io/v1
kind: VolumeSnapshot
metadata:
  name: nklave-data-prerestore
  namespace: nklave
spec:
  volumeSnapshotClassName: csi-snapclass   # the class your cluster uses
  source:
    persistentVolumeClaimName: data-nklave-0
YAML
kubectl -n nklave wait --for=jsonpath='{.status.readyToUse}'=true volumesnapshot/nklave-data-prerestore --timeout=10m

# 3. Delete the claim. The StatefulSet recreates it from the template only after
#    the old claim is gone, so delete it while the set is scaled to zero.
kubectl -n nklave delete pvc data-nklave-0
```

```yaml
# data-nklave-0-restored.yaml
apiVersion: v1
kind: PersistentVolumeClaim
metadata:
  name: data-nklave-0
  namespace: nklave
spec:
  accessModes: ["ReadWriteOnce"]
  storageClassName: standard          # same class as the original PVC
  resources:
    requests:
      storage: 10Gi                   # same size as the original PVC
  dataSource:
    name: nklave-data-20250101t000000z   # the snapshot you are restoring from
    kind: VolumeSnapshot
    apiGroup: snapshot.storage.k8s.io
```

```bash
kubectl apply -f data-nklave-0-restored.yaml
kubectl -n nklave wait --for=jsonpath='{.status.phase}'=Bound pvc/data-nklave-0 --timeout=10m

# 3. Start the signer again and check the watermarks.
kubectl -n nklave scale statefulset/nklave --replicas=1
kubectl -n nklave port-forward svc/nklave 9000:9000 &
curl -s http://127.0.0.1:9000/admin/state
```

## 5. Restoring an older backup: the watermark rule

**Never sign below the last watermark, even if the backup you restored is
older.** A restored state that is behind reality is exactly the condition that
causes a slashing.

The rule:

1. Find the **newest** source of slashing-protection data you have. In order of
   preference: the live `data_dir` you moved aside in 4.1, the newest rotated
   checkpoint, another replica, or the validator client's own slashing
   protection database.
2. Export an EIP-3076 interchange from that newest source.
3. Restore the older backup.
4. Import the interchange into the restored `data_dir` **before** starting the
   signer.
5. Start the signer and confirm the watermarks are at least as high as the
   interchange's.

```bash
# 1. Export from the newest source (here: the state we moved aside).
cargo run -p nklave-server --bin slashing-protection -- \
  export -o newest-interchange.json -d ./data.before-restore-20250101T000000Z

# 2. Restore the older backup (section 4.1 steps 2-3), then import.
cargo run -p nklave-server --bin slashing-protection -- \
  import -i newest-interchange.json -d ./data

# 3. Start the signer and verify.
NKLAVE_KEYS_DIR=./keys NKLAVE_DATA_DIR=./data NKLAVE_KEYSTORE_PASSWORD=testpassword \
  cargo run -p nklave-server --bin nklave &
curl -s http://127.0.0.1:9000/admin/state
```

Two things to know about `slashing-protection import`
(`crates/nklave-server/src/bin/slashing_protection.rs`):

- It writes `checkpoint.json` with `sequence: 0` and a zero state hash, and it
  does **not** rotate the previous checkpoint into `checkpoint.json.1`. Take a
  copy of `data_dir` before importing.
- Because the imported checkpoint has sequence 0, the server replays the whole
  `decisions.log` on the next start. **Keep `decisions.log`** — it is what
  restores the hash chain and the watermarks recorded after the import.

If the interchange and the restored log disagree, the signer will refuse with
`REFUSE_STATE_ROLLBACK`. That refusal is correct. Resolve it by importing a
newer interchange, not by deleting the log.

## 6. Migrating to a new host

```bash
# On the old host: stop the signer, then take a stopped-signer backup (3.1).
# Copy the state archive and the key directory separately, over an encrypted
# channel.

# On the new host:
mkdir -p ./data ./keys
tar -xzf nklave-data-20250101T000000Z.tar.gz -C ./data
# ... copy the keystores into ./keys ...

# Start the signer and verify before pointing the validator client at it.
NKLAVE_KEYS_DIR=./keys NKLAVE_DATA_DIR=./data NKLAVE_KEYSTORE_PASSWORD=testpassword \
  cargo run -p nklave-server --bin nklave &
curl -s http://127.0.0.1:9000/upcheck
curl -s http://127.0.0.1:9000/api/v1/eth2/publicKeys
curl -s http://127.0.0.1:9000/admin/state
```

Only after the watermarks look right, stop the validator client on the old host
and start it against the new signer. **Never run two signers for the same keys
at the same time** — that is the failure mode behind most real slashings.

## 7. Migrating from Web3Signer

EIP-3076 interchange is the portable format; both signers speak it.

```bash
# 1. Export from Web3Signer (its own CLI).
web3signer slashing export --network=mainnet --slashing-protection-db-url=... \
  --slashing-protection-db-username=... --slashing-protection-db-password=... \
  web3signer-interchange.json

# 2. Import into a fresh nklave data directory.
mkdir -p ./data
cargo run -p nklave-server --bin slashing-protection -- \
  import -i web3signer-interchange.json -d ./data

# 3. Start nklave and check the watermarks before switching the client over.
NKLAVE_KEYS_DIR=./keys NKLAVE_DATA_DIR=./data NKLAVE_KEYSTORE_PASSWORD=testpassword \
  cargo run -p nklave-server --bin nklave &
curl -s http://127.0.0.1:9000/admin/state
```

To go the other way (nklave back to Web3Signer, or nklave to another signer),
export from nklave and import on the other side:

```bash
cargo run -p nklave-server --bin slashing-protection -- \
  export -o nklave-interchange.json -d ./data
```

`export` requires the checkpoint to carry a genesis validators root; if it does
not, the command fails with `Checkpoint does not have a genesis validators root`.

> `nklave-cli` does not expose slashing import/export yet, despite what its
> README says. Use the `slashing-protection` binary above. `nklave-cli` is still
> useful for read-only checks against a running signer:
> `nklave checkpoint info ./data/checkpoint.json`,
> `nklave checkpoint list ./data`, `nklave validators watermarks`.

## 8. Verifying this runbook locally (test keys only)

Never use real validator keys for this. Generate throwaway keystores:

```bash
cargo build --workspace
cargo run -p nklave-server --bin generate-test-keys -- \
  --count 2 --output ./keys --password testpassword

NKLAVE_KEYS_DIR=./keys NKLAVE_DATA_DIR=./data NKLAVE_KEYSTORE_PASSWORD=testpassword \
  cargo run -p nklave-server --bin nklave &
curl -s http://127.0.0.1:9000/upcheck
```

Then walk the runbook end to end:

1. `POST /admin/checkpoint`, stop the signer, and take a backup (3.1).
2. Restart, sign nothing, and confirm `checkpoint.json` and `checkpoint.json.1`
   exist in `./data`.
3. Restore the backup into a clean `./data` (4.1) and confirm `/admin/state`
   matches the pre-restore watermarks.
4. Export an interchange, restore an older copy of `./data`, import the
   interchange (section 5), and confirm the watermarks are preserved rather
   than rolled back.

Finally run the repo checks from [AGENTS.md](../AGENTS.md):

```bash
cargo fmt --all -- --check
RUSTFLAGS=-Dwarnings cargo clippy --workspace --all-targets
cargo test --workspace
```
