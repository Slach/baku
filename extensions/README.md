# Default extensions

`defaults.json` is the reviewed set of packages and grants shipped in Baku.
The build installs them in a disposable project, verifies every operation and
checks each canonical root against `pkg`. The binaries embed only the lock and
content-addressed blobs. There is no install step at startup or dependency on
a checkout. Defaults must be self-contained (no external asset packs).

Packages follow `baku.extension/1`: one `baku.ext.json` (the legacy spelling is
`extension.json`), `integrity.json`, schemas and the closed ESM graph. Keep
package bytes LF-stable. After changing a file, update its byte length and
BLAKE3 in `integrity.json`, bump the manifest version and review the new root
reported by `ba ext install <directory> --project <fresh-temporary-directory>`
using the previous binary. The root is the domain-separated BLAKE3 of the
two JCS digests, not a hash of a tarball or directory.

`await ba.extensions.use(id)` selects the `api` operation or a package's sole
operation, submits `{}` through the usual plan/apply facade and returns its
output. The existing `{module, input}` form returns the complete operation
receipt. A bare bundled ID imports the verified `submit` facade, never a file
from `module_paths`. Project pins and their grants override the entire ID;
removing a pin reveals the default. Search omits disabled packages; inventory
(`ba ext list` or `ba.extensions.list().items`) includes them.

`ba ext disable ID` and `ba ext disable --all-defaults` edit the user's
`baku/extensions.json` in the platform configuration directory. Pass
`--project DIR` for `DIR/.baku/extensions/policy.json`. `enable` reverses the
matching restriction. Both files accept this shape:

```json
{"extensions":{"defaults_enabled":true,"disabled":["example.pack"]}}
```

All restrictions combine. Disabling defaults leaves explicit pins usable;
disabling an ID excludes all origins. A daemon's flags are a ceiling. Clients
can narrow access per invocation with `--no-default-extensions` and repeatable
`--disable-extension ID`, or `BAKU_NO_DEFAULT_EXTENSIONS=1` and
`BAKU_DISABLE_EXTENSIONS=id1,id2`. Per-run `no_default_extensions` and
`disable_extension` (array) travel with the request, including queued jobs.
