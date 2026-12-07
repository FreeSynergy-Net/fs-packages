# fs-packages (FreeSynergy.Packages) – design

> **Status 26.11.2026:** the Blinc window (`crates/fs-packages-app`) was taken out of the workspace (decision C1; the installer frontend follows as a Forms description). The code stays in the repo and in the archive (tag `archive/pre-stw-2-pre`, branch `archiv/2026-11-26/pre-stw-2-pre`). Sections about the window, the typing test and fs-components describe that archived state. The typing-test workflow was removed.

## Purpose
The store installs and updates FreeSynergy packages and itself. A package is a program, a frontend, a component or a
theme (ADR 0036, 0021). Packages come from a list of Git sources. Every download is checked against an OpenPGP
signature (ADR 0051), a failed update is rolled back, and a running program is never replaced. The launcher updates
itself automatically, by the same path as any other package.

Ideas from the function analysis `temp/research/craft-launcher.md` are used as ideas only, nothing is copied (ADR 0013).

## Pattern map
| Part | Pattern | Why |
|------|---------|-----|
| `source` – the list of Git sources | Repository (`SourceRepository`) | Storage of the list is swappable; the rule "reference source can be disabled, never removed" sits behind the trait. |
| `package` – name, kind, version, format | Value object / Newtype | Valid on construction, compared by value. |
| `signature` – may this package be installed | Specification (`SignaturePolicy`) | A pure predicate over the verification outcome, combinable later (e.g. with a trust level). From `fs-lib-signature`. |
| `signature` – checking bytes against a signature | Strategy (`SignatureVerifier`) | The OpenPGP implementation is swappable; tests use a fake. From `fs-lib-signature`. |
| `signature` – `VerifiedPackage` | Capability object | Only `VerifiedPackage::checked` (policy plus outcome) hands it out; holding it is the right to install. An unsigned package cannot even be passed to an installer. |
| `fs-lib-signature` – rPGP behind `SignatureVerifier` | Adapter | Wraps the foreign `pgp` crate in our trait. rPGP (MIT OR Apache-2.0), not sequoia (LGPL). |
| `fs-packages-sources` – TOML file | Repository (file-backed) | The file holds only the user's sources and a `disabled` list; the reference source is never an entry, so deleting it from the file cannot remove it. |
| `words` – texts for people | none | Sentences as constants with named placeholders (coding rules 2a); no behaviour besides one pure fill function. |
| `strategy` – how a package is installed | Strategy (`InstallStrategy`) | rpm via dnf, Flatpak, AppImage, tar.gz: one trait, one implementation per way. |
| `state` – course of one installation | State (enum plus one transition fn) | `Failed` has exactly one way out: `RolledBack`. |
| `update` – update and roll back | State plus `InstallStrategy::restore` | There is one operation so far (install/update with undo); a `Command` trait with `apply`/`invert` comes when remove is added and there are two or more commands. |
| `update` – running check | Strategy (`RunningCheck`) | The OS check is outside the core. |

## Engine and frontend (ADR 0021)
`fs-packages-core` has no input or output: no network, no files, no GUI. An engine crate will implement the traits
(`gix`, a real OpenPGP library, dnf/Flatpak calls). Frontends (Blinc GUI, CLI, web page) are packages of their own and
talk to the engine through the contract below. They are interchangeable.

## Rules fixed in code
- The built-in reference source: `reference = true`. `set_enabled(false)` works, `remove` fails with `ReferenceSource`.
- Trusted key fingerprint, built in: `16A4A3EE563AEF51FCF0C55DED7B57C4A1904342`. A checksum from the same release is not a signature.
- Outcome other than `Valid` with the trusted fingerprint: no `VerifiedPackage`, so no install.
- Update order: running check, install (previous version remembered), on error `Failed` then `invert` then `RolledBack`.

## Catalog format (decision, step 2)
Standard: **AppStream collection metadata, XML** (freedesktop). Reasons: it is the format `dnf`/GNOME Software/Flathub
already use, it has `<releases>`, `<artifacts>` with `<location>` and `<checksum>`, and it allows extensions through
`<custom><value key="fs:...">`; the DEP-11 YAML variant is the same data for Debian and adds nothing for us. A source
is a Git repo with `catalog.xml` and `catalog.xml.asc` (detached OpenPGP signature over the catalog). Extension keys:
`fs:kind` (program, frontend, component, theme; default program), `fs:format` (tar.gz, rpm, deb, exe, flatpak, appimage; default
tar.gz), `fs:signature` (URL of the detached signature of the release file), `fs:facets` (ADR 0061, comma separated
facet ids of a program; each facet is its own component with a logo, installing it installs the program). A component
without `fs:signature`, without sha256, or with a version that is not `major.minor.patch` is **reported as skipped,
never offered and never dropped silently** (`fs-packages-catalog`, `Catalog::skipped`). The facet list format is
provisional until a first program ships facets.

## Contract `store.capnp` (in `fs-interfaces` v0.48.0, draft; the sketch below is the older first form)
```
interface Launcher {
  sources        @0 () -> (list :List(Source));
  addSource      @1 (url :Text) -> (id :Text);
  setEnabled     @2 (id :Text, enabled :Bool) -> ();
  removeSource   @3 (id :Text) -> ();        # error referenceSource for the built-in one
  available      @4 () -> (list :List(Package));
  installed      @5 () -> (list :List(Package));
  install        @6 (name :Text) -> (job :Job);
  update         @7 (name :Text) -> (job :Job);   # self-update is update("fs-packages")
  watch          @8 (job :Job, sink :Sink) -> ();
}
struct Source  { id @0 :Text; url @1 :Text; enabled @2 :Bool; reference @3 :Bool; }
struct Package { name @0 :Text; kind @1 :Kind; version @2 :Text; format @3 :Format; source @4 :Text; }
enum Kind   { program @0; frontend @1; component @2; theme @3; }
enum Format { rpm @0; flatpak @1; appImage @2; tarGz @3; }
enum Phase  { pending @0; verified @1; installing @2; installed @3; failed @4; rolledBack @5; }
```
Risk marks (ADR 0021): `install`, `update`, `removeSource` are write operations set by the engine.

## Probe against a real release (step 5, partly done 2026-11-08)
Draft `v0.6.1-rc.2` of `fs-tasks` (made by `fs-release`, fetched with `gh release download`, because drafts are not
public): the built-in `PgpVerifier` accepts `fs-tasks-server-0.6.1-rc.2-linux-x86_64.tar.gz` with its `.asc` as `Valid`
for `16A4…4342`, and rejects it after one flipped byte (`tests/real_release.rs` of `fs-lib-signature`, runs when
`FS_PROBE_FILE`/`FS_PROBE_SIG` are set). **Done 2026-11-08:** the whole chain through a local `file://` Git catalog: `fs-packages install file:///tmp/probe/cat fs-tasks-server --trust-key testkey.pub.asc` cloned it with `gix`, verified the catalog (signed by a throw-away test key made with gpg), checked sha256 and the real release signature, installed `0.6.1-rc.2` and `fs-packages installed` lists it. Without `--trust-key` the same catalog is refused (`CatalogSignature`). `--trust-key <file>` trusts an extra public key for that one run only; the built-in key always stays trusted. The old note follows.

Old note: installing it through a catalog. Blockers: (1) fixed 2026-11-08: `Version` now has a pre-release part; (2) a local
catalog needs a signature by the release key, which only the user holds. Options for (2): the user signs a test catalog,
or a test-only trusted key for local sources.

A single top directory named after the package (`fs-tasks-server-0.6.1-rc.2-linux-x86_64/`) is stripped on install, so the program sits directly in `current/<name>/`; other single directories such as `bin/` are content and stay.

## Review of 2026-11-08 (second agent) and what was done
Fixed: symlink/hard-link tar entries refused (could write outside the root); `./` prefixed archives accepted; unpacking
goes to a sibling directory and is renamed, an installed version is never touched again (reinstall cannot destroy the
working install); the verified bytes go to the unpacker directly (no predictable staging file to swap); package names
must be plain file names (`PackageName`); a catalog offering an older version than the installed one is refused
(`Downgrade`, replay); the CLI verifies the catalog signature before showing or believing anything and tries the next
source when one fails; the root is made absolute; unpacked size and entry count are capped; catalog: a bad old release no longer hides
a good one, artifacts are chosen by platform, duplicate ids are reported. Contract: source per call, `JobFailure`,
`rollbackFailed`, `uninstall`, `refresh`, signer and version on `Job`.
**Not fixed yet (named limits):** the catalog has no serial/timestamp, so a replayed catalog is only caught when an
older version than the installed one is offered (a freeze, i.e. the same old catalog forever, is not detected); trust is
one flat list, not per source or per name space (a test key given with `--trust-key` is valid for every name in that run);
the OpenPGP check does not look at key or signature expiry, subkey flags or subkey revocation; `ProcRunningCheck` does
not see programs started through an interpreter; the real error behind `RolledBack` is not carried up; a symlink in a
package archive is refused, which will need a rule (relative and inside the package) when a package needs one.

## Packaging and gate (step 7, prepared 2026-11-08)
`.github/workflows/check.yml` (push gate of `fs-release`) and `release.yml` (binary `fs-packages` (the GUI binary `fs-packages-app` existed until 26.11.2026), app id
`net.freesynergy.Packages`). Workspace version `0.1.0-rc.1`, so the first tag is `v0.1.0-rc.1`, a pre-release; the draft is signed only
once the repo has the signing secrets. `check_rust_rules.py` is green locally (0 errors); `lib.rs` files hold only modules and re-exports.
rpm (done in code, tested with a fake commander only): `Rpm` writes the verified bytes to a private file (0700 dir, 0600, `O_EXCL|O_NOFOLLOW`) and runs `pkexec dnf install -y <file>`; root is asked by pkexec, never by us. dnf is one transaction, so `restore` has nothing to undo; a downgrade is the person's decision. Limit: the running check does not see programs installed under `/usr`. Not yet run for real.
Not yet tried: the remote run of both workflows, build dependencies of Blinc on the CI runner (`apt-packages` may be needed), rpm via dnf.

## Lesson of v0.1.0-rc.1 (2026-11-08)
The release workflow signs with the **subkey** `372A…C097`, but the public key embedded in `fs-packages-pgp` was the older file
without that subkey, so our own verifier rejected the store's own release (`Invalid`) while `gpg` accepted it. Found by the
real-file probe (`FS_PROBE_FILE`), not by the generated-key tests. Fixed in `0.1.0-rc.2` by embedding the current
`fs-release/release-signing-key.asc`. rc.1 is public and cannot install anything signed by the subkey; use rc.2.
When `fs-release` rotates the key or subkey, the file in `keys/` of `fs-lib-signature` must follow, with a new release of the library and a lift here (a test against a
real signed release belongs in the release checklist).

## One binary (ADR 0063, 2026-11-08; replaces the two-binary naming of the same day)
`fs-packages` is the only binary (crate `fs-packages`, `crates/fs-packages`). No arguments: since 26.11.2026 an error message (the window was taken out, see below); it was the window (`fs-packages-app::gui::run`).
Subcommands as in git: `fs-packages sources|available|install|update|installed ...` (`fs-packages-cli::run`), `fs-packages serve`
(server; answers "not built yet" until `fs-packages-server` exists). The other crates are libraries. Pattern: Facade over
Command. The Cargo feature `gui` is gone (26.11.2026). rpm, menu entry "FreeSynergy.Packages" (`packaging/net.freesynergy.Packages.desktop`) and the
catalog list only `fs-packages`.

## Window resize crash (found by the user, 2026-11-08; solved by Q0, 2026-11-11)
Enlarging the window aborted with a wgpu validation error (copy into a swapchain texture one frame behind). Cause was in
`blinc_app` 0.6.0; the fix lives in our Blinc fork (tag `fs-blinc-2`). Until Q0 the store carried a `[patch.crates-io]` for it,
which is gone: see "One Blinc" below.

## One Blinc (Q0, 2026-11-11)
The store has no `blinc*` dependency and no `[patch]`. Blinc comes only through `fs-components` (git tag `v0.0.8`, which
pins our fork once, `fs-blinc-3`); the window code writes `use fs_components::blinc::layout::...` (re-export of layout, cn, core, app,
animation, theme, noto_emoji). All `fs-components*` dependencies stand on the same tag. `.fs-rules.toml` has
`blinc = "components-only"`, so `fs-release`'s `check_blinc` fails the repo on a `blinc*` line, a `[patch]` or two tags.
Blinc macros (`flow!`, derive) are not used by the store. Moving to a new fs-components tag: `scripts/bump-components.sh` of fs-release.

## Server and window, update, `--demo` (Q0, 2026-11-11)
- `fs-packages serve` answers as `run_until_signal_as(socket, ServerIdentity::new("fs-packages", version), ...)`: a client of
  another version can replace it (`connect_matching`), and it answers `Control.stop`. The window needs no handshake: it talks
  to the engine in the process, not to a server (a Cap'n Proto `StoreBackend` may change that; then it uses `connect_matching`
  with `CommandStarter::new(current_exe, ["serve"])` and shows `HandshakeError` with "Try again").
- `--facet NAME` of the window is read by `fs_interfaces::rpc::facet_from_args`/`parse_facet`; the store has one view, so a valid
  facet changes nothing and a bad one is an error.
- **End server after an update (job step).** `fs-<name> serve` of a program is ended in order by `end_server`: it asks
  `Control.stop` over the socket (`--socket` of its command line, else the default `<name>.sock`). The process to wait for is the
  OWNER OF THE SOCKET (peer credentials, `SO_PEERCRED`), not a process found by its command line; a server older than `Control`
  answers `Unsupported` and then that owner gets SIGTERM through `rustix` (never this process, never PID 1 or lower, no external
  `kill`, never SIGKILL). Only a server whose socket cannot be reached at all is signalled by the process id of the `/proc`
  scan, and only while its command line still is the one found. Known gap: a process id can be reused between check and signal (a
  `pidfd` would close it; same follow-up as in `fs-interfaces`). `fs-interfaces` v0.0.17 keeps `server_pid`/`terminate` private
  (`pub(super)`), so the store does the same with `tokio`'s `peer_cred` and `rustix` itself; they should become public there.
  This happens before the files are replaced (a running program is never replaced) and again as the last job step after a good
  install (`ending.rs`): a server that runs now is asked `Control.version`; one that already says the new version (the window
  started it meanwhile) is left alone, any other (also one that does not answer) is ended. Each server gets `END_WAIT` =
  `FINISH_TIMEOUT` of `fs-interfaces` + 5 s (35 s), so a busy server that finishes its work is not taken for "did not end".
  A failed install, or a server that does not end, starts the servers that did end again (old version); after a good install
  the new server is NOT started here, the program's own window starts it (`connect_matching`). A server that cannot be ended is
  never silent: `InstallFailure::ServerNotEnded` -> `JobError::ServerNotEnded`; the job is installed, the register is updated, and the
  page says "installed, but the old background server could not be ended: <why>". Tests with fake servers:
  `fs-packages-engine/tests/end_server.rs` and the unit tests of `ending.rs` (new server running already, old server, stubborn server).
  **Windows:** `servers.rs` and `end.rs` have `cfg(unix)` where it uses Unix API and answers "nothing found" / `Unsupported` otherwise; the
  replacement follows in the win-port (the rest of the engine, links, tar.gz, facets, is Unix-only as before).
- **`--demo` / `--view sources` (for the typing test only).** `fs-packages --demo` runs the window over sealed in-memory parts
  (`demo::parts`): `DemoBackend` (one reference source, three programs; a job installs nothing and says so), `DemoUpdates`
  (settings and findings in memory; its check refuses, so no `fs-packages background`, no catalog over the network, no `updates.toml`,
  no notification), no check at the start, `DemoLauncher` (starts no process, opens no address), and no menu entry is written.
  Proof: `fs-packages-app/tests/demo.rs`. Why: `fs-release/actions/typing-test` starts the binary on
  a virtual screen and types into a text field; the real engine would read the person's folders, clone catalogs and install. `--view
  sources` opens on the page with the field "Git address of a source". Workflow `typing-test.yml` calls the action with
  `--demo --view sources --size 900x640` and `click-in-window: 300,190`; on GitHub the time is only reported.

## Facets as commands (ADR 0063 addendum, 2026-11-08; format provisional, built 2026-11-08 for the links and menu entries)
A facet gets its own command as a symbolic link to the program (`fs-contacts` -> `fs-people`); the program reads `argv[0]`
(like busybox) and opens that facet, `fs-contacts admin` is the facet's admin. For the store this means, on installing a
program: for every facet in its catalog entry, create the link in `~/.local/bin` and a menu entry (`.desktop`) with the facet's
icon ("FreeSynergy.People", "FreeSynergy.Contacts"); on removing: take both away again, and only links that point into the
package. Catalog format: the program's `fs:facets` (comma separated command names) names the links; a facet's display name
and icon come from its own component (`<name>`, `<icon type="remote">`), whose `fs:facet-of` names the program. Facet names are
reserved project-wide: the store refuses a link whose name already exists and is not its own. Built: `fs-packages-engine::link_facets/unlink_facets`; links point to the program (`<package>` or `<package>-app`), menu entries `net.freesynergy.<command>.desktop` (marked `X-FreeSynergy-Managed=true`; only such files and links into the package are ever replaced or removed), the facets made are kept in `installed.toml` so `remove` can take them away; GUI installs do the same as the commands. No icons yet; a facet's own name and icon from its catalog component are not read yet (the name is derived from the command).

## TUF (ADR 0062) – roles and keys, proposal for the user to confirm (2026-11-08)
Library: `tough` 0.24 (MIT OR Apache-2.0, builds here); client = `RepositoryLoader`, publishing = its editor. TUF keys are
raw Ed25519 (or RSA/ECDSA) keys, **not OpenPGP keys**; gpg cannot sign TUF's canonical JSON. So the OpenPGP key `16A4…4342`
cannot literally be the TUF root key. Proposal that keeps the chain of trust on `16A4…4342`:
- `root`: 2 of 3 offline Ed25519 TUF keys of the user, expiry 1 year. The first `root.json` is **built into the store** (like the
  OpenPGP key) and `root.json` is published with a detached OpenPGP signature by `16A4…4342`; a new root is accepted only
  when TUF's rotation rules hold **and** that signature is valid. So both the TUF keys and the project key must agree.
- `targets`: a CI key (Ed25519, secret in `fs-catalog`), expiry 3 months; lists `catalog.xml` and the package files with hashes.
- `snapshot` and `timestamp`: another CI key, expiry 7 days / 1 day (renewed by a scheduled CI run), so a mirror cannot
  keep an old state alive. A mirror that serves expired metadata is refused (the freeze attack named in the review).
- The OpenPGP signatures on catalog and packages stay (ADR 0051): TUF protects against rollback, freeze and mix-and-match;
  the OpenPGP signature protects the content, and works without TUF for a plain download.
The user must make the root keys; the CI keys are made in `fs-catalog` by a workflow. Not built yet.

## Register, automatic updates, commands on the PATH (2026-11-08)
`installed.toml` (in the store root) records per package: version, source (Git address) and `auto_update` (default on).
`fs-packages update` / `update --all` updates every package with automatic updates on, each from its own source; one failing
package does not stop the others. `fs-packages auto <name> on|off` switches one package. `fs-packages timer enable|disable|status`
installs a systemd **user** timer (daily, 5 min after boot, random delay) that runs `fs-packages update --all`; the store updates
itself the same way (package `fs-packages` in the catalog). After an install the executables at the top of the package are linked
into `~/.local/bin` (or `FS_PACKAGES_BIN`) through `current/<name>/`; foreign files of the same name are never replaced; `remove`
takes the links away. Rollback is the one of `run_update`. **Not yet:** TUF checks in the update path (catalog signature and
the no-downgrade rule apply), programs asking the store for updates through `store.capnp` (needs the server), a per-program
reminder in the programs. `fs-packages check` lists newer versions without installing (for a start-up hint). Known gap: `fs-catalog` is signed by CI in a second commit, so for a few seconds after a push `catalog.xml` and `catalog.xml.asc` do not match and clients refuse the catalog (safe, but noisy); fix: sign before pushing, or publish the pair in one commit. The reference source is now `https://github.com/FreeSynergy/Catalog`.

## Freshness until TUF is built (2026-11-08)
The catalog root carries `fs-serial` (Unix time of generation, only goes up) and `fs-expires` (21 days later). `fs-catalog`'s
workflow regenerates and signs every Monday and on a change, and commits `catalog.xml` and `catalog.xml.asc` in one commit
(so the signing gap named above is closed). The store checks after the signature: past `fs-expires` -> refused (freeze, a mirror
serving an old copy); lower than the highest serial seen for that source (`serials.toml`) -> refused (rollback); a catalog
without them is accepted. This covers rollback and freeze for the catalog but not mix-and-match or key compromise; those are what
TUF adds (`tough`, roles above). The same check runs in the commands and in the window.

## Install mode and commands (2026-11-08, user test)
Rule (user): the store installs the way it was installed itself. `preferred_format()` is `Rpm` when the running executable belongs
to an installed rpm (`rpm -qf`), else `TarGz`. With `Rpm` and rpm artifacts in the catalog (`fs-format="rpm"` + `fs-signature` on
each artifact, all rpms of the release), every rpm is checked (sha256 + signature) and `pkexec dnf install -y <all>` runs once; with
no rpm offered it falls back to the `tar.gz`. Commands (ADR 0063): only `fs-<name>` (and the facets) are put on the PATH, not
`-app`/`-server`; `fs-<name>` links to `<name>` or `<name>-app` (in the package or in `/usr/bin`), and the menu entry "FreeSynergy.<Name>"
runs it. The store makes its own menu entry at the first start of the window. Open (named): the shipped `fs-tasks-app` stores in memory by
default (`--store`): a program from the store must never lose data by default (Thread G/R); the server is not started by anything yet; icons.

## The package of the system (Thread D, 2026-11-10)
Rule (user, 2026-11-09): the store knows the system and offers the matching package: rpm, deb or exe; what it cannot do says
`Unsupported` out loud. Pattern: Strategy selection (`System` picks the format; `Rpm` and `Deb` are `InstallStrategy`
implementations over the same `Commander`, sharing the file handling in `native.rs` as a Template method).
- **System:** `detect_system()` reads `ID`/`ID_LIKE` of `/etc/os-release` (debian, ubuntu -> `Deb`; fedora, rhel, centos, rocky, almalinux ->
  `Rpm`, the dnf families; anything else `Other`, also openSUSE: it has rpm but `zypper`, no installer for it); on Windows (`cfg!(windows)`) it is `Windows`.
- **Format:** `format_for(system, owned)`: `Rpm`/`Deb` when the store itself belongs to an installed package of that system
  (`rpm -qf` or `dpkg -S`), else `TarGz` (a store unpacked by hand brings tar.gz, as before); `Windows` -> `Exe`.
- **Catalog:** artifacts next to the main file with `fs-format="rpm"`, `"deb"` or `"exe"`, a `platform` that fits this machine
  (`<arch>-...<os>...`) and `fs-signature`. They never become the main file. `CatalogEntry` has `rpms`, `debs`, `exes`.
- **Install:** all deb of a batch go into ONE `pkexec apt-get install -y --no-remove <files>` (like rpm and dnf; `--no-remove` because apt, unlike dnf, would otherwise remove conflicting packages without asking). Checked by hand in a
  `debian:13` container: apt installs a 0600 file from a 0700 directory of another user, `dpkg-query` reports `ii |1.2.3`,
  `apt-get remove` takes it away. `native_installed_version` asks rpm or dpkg by system; `remove_native` removes accordingly.
- **Fallback:** a deb system whose release has no deb gets the `tar.gz` (it works). A release with a different main
  format than tar.gz/rpm/deb (flatpak, appimage) stays `Unsupported(format)` as before.
- **Unsupported (explicit):** on Windows `plan` answers `Unsupported(Exe)` ("the Windows setup.exe cannot be installed by the store
  yet"): there is no installer for it, and `fs-packages` itself does not build for Windows (`std::os::unix` in the installers). The
  catalog and the choice are tested; running the setup.exe is not built. Open: Windows store, `Msi`/zip as alternatives.
- A main file (`fs:format`) that is a deb is `Unsupported(Deb)` for a store that is not a deb store. A release with only exe files has no main file and is `NotOffered` on Windows (open with the Windows store).
- **Contract:** `store.capnp` `PackageFormat` got `deb @4` and `exe @5` (fs-interfaces, tag v0.0.3).
- **v0.0.9 (R5 findings of v0.0.8):** (1) no exe/zip for the store is intended and now written down: the engine is Unix-only (symlinks, `/proc`, file modes), so `windows-targets` stays empty and a Windows store would be `Unsupported`; (2) the deb binary differed from tar.gz/rpm because `cargo deb` stripped an already stripped file (same BuildID, 256 bytes fewer): fs-release now calls `cargo deb --no-strip`; (3) `fs-catalog/scripts/gen_catalog.py` now writes rpm, deb and exe artifacts (x86_64 and aarch64).
- **Not tested here:** `pkexec` with a real person's password (as for rpm); Ubuntu apt (only Debian 13 by hand).

## Look for updates, tell the person (2026-11-08, user wish after the rc.9 test)
`settings.toml`: `check` = off | start | daily (default) | hourly, `install` = ask (default) | auto, `notify` = on (default).
`fs-packages settings [check .. | install .. | notify ..]` shows and sets them; `fs-packages background` is the check the timer runs
(`timer enable` follows `check`: hourly -> 1h, daily -> 1d): it fetches the sources (signature and freshness checked),
compares with the register, writes `updates.toml` (updates, programs new since the last check, the names offered; no "new" flood on the
very first check), tells the person (`notify-send`, and the launcher badge as Unity `LauncherEntry` count over `gdbus`; both best effort, switched off by
`notify off`) and installs by itself only with `install auto`. The window reads `updates.toml` for "Updates (n)" and the "New" marks.
**Measured (release build, 13 MB package, 2026-11-08):** catalog 0.65 s, download 2.8 s, sha256 0.01 s, signature 0.02 s, unpack 0.16 s
(`FS_PACKAGES_TIMING=1` prints the steps). So a slow rpm update is `pkexec`/`dnf`; dnf now gets `--setopt=metadata_expire=never`
(a local rpm needs no repository refresh; dry run 1.5 s -> 0.65 s with cache). The time spent typing the password in the pkexec dialog is not ours.

## `fs-packages-server`: the store as a module (2026-11-08 first slice, STW-2a 2026-11-26)
Programs never download by themselves; they ask the store ("is there an update for me?") over `store.capnp` on a Unix
socket (`$XDG_RUNTIME_DIR/freesynergy/store.sock`), started by `fs-packages serve [--socket PATH]` (feature-independent). Since STW-2a the
SAME socket also serves the store as a module (`module_v1`, FormSource): the forms `package`, `source`, `job`, and the eight commands of K7.
Crate `crates/fs-packages-server` only translates; the shared server side (socket, peer check, `Guarded`, problems) is `fs-rpc`
(one stand per fs crate: fs-interfaces 71809eaa, fs-rpc cde5b025).

| Pattern | Where |
|---|---|
| Facade | `lib.rs` declares modules and re-exports only |
| Strategy | trait `StoreView` (sources, available, installed): the server asks it, never reads files itself; `StoreRules: RightsRules` is the one rights rule; trait `SystemPackages` is the port every write goes through |
| Adapter | `LocalStore` puts `sources.toml`, `installed.toml`, the signed catalogs and `rpm -q` behind `StoreView`; `wire.rs` puts values onto the wire; `rows.rs` puts records onto form rows |
| Template method | `catalogs.rs`: clone, verify signature, parse, check freshness; `StoreCore` gives only reading and changing, the order check -> change -> report stands once in `fs_rpc::Guarded` |
| Command | `StoreCore` + `StoreCommand` (enum, key `<record kind>.<verb>`, one `match` in `apply`; no `invert` yet); `serve_command` is the subcommand `fs-packages serve` |
| Decorator | `StoreGuarded` = `Guarded<StoreCore>`: asks `StoreRules` before every `page` and `apply` |
| Value object | `Capabilities` built once; `Job` (a job record) |
| Null object | the write methods of `store.capnp` are refused for good (K7: "deprecated: use the command of the form source"); `NoSystem` is the default `SystemPackages` and answers every write `unsupported` (501) |
| Test double | `FakeSystem` (a `SystemPackages` that records its calls) |

**Who may write:** only a person. Every write (and taking a change back) goes through the FormSource commands of `StoreCore` under `Guarded` with
`StoreRules`: `Actor::Person` is allowed, every other actor (bot, unknown variant) gets `person-only` (403); reading and `watch` are free; an unknown
key is refused for everybody (`unknown`); nothing is hidden. The actor comes from the peer check (`OsUserIsPerson`), the person from `LocalPerson`; without
a person the form source does not start and only the contract runs (fails closed). "Person" means today: any process of the same OS user (ADR 0054,
open point 1; to be settled before STW-3).

Answers of the contract: `capabilities`, `supportReport`, `sources`, `available` (signed catalogs of enabled sources, as
`fs-packages available`), `installed` (register `installed.toml`; the version `rpm -q` reports wins, then the format is `rpm`; kind
is `program` and format `tarGz` otherwise, as the register does not hold them). **Refused for good, with a sentence:** `addSource`,
`setEnabled`, `removeSource`, `refresh`, `install`, `update`, `uninstall` (they would bypass `Guarded`), and `job`, `subscribe`.

**Honest state (STW-2a):** the commands are checked and recorded, but nothing is installed: the default port `NoSystem` answers `unsupported`
until PackageKit comes with STW-3 (`FakeSystem` stands in for it in the tests). Jobs are held in memory (job records in fs-objects: STW-2b/4a),
no change feed yet, level 1 (no `write_by` log, so no `changes` and no `revert`). The command list is in `catalog/commands.json`.

## TUF client (2026-11-08, first slice)
`fs_lib_tuf::read_target(root, metadata_dir, targets_dir, name)` (crate `fs-lib-tuf` from the registry `freesynergy`; the copy `fs-packages-tuf` that stood here is removed) reads a file through `tough` 0.24: signatures of the chain
root -> timestamp -> snapshot -> targets, versions, expiry, and the target's length and hash are checked before a byte is returned
(5 tests against the TUF reference-implementation repository: a listed file is read; an unlisted, a changed file, damaged metadata and an unrelated root
are refused). In the store: when `FS_PACKAGES_TUF_ROOT=<root.json>` is set, a source must carry `tuf/metadata` and `tuf/targets` and its `catalog.xml`
must be the exact file the metadata signs; else the source is refused. **Not done:** the project's own root (the user makes the root keys and signs
`root.json` with `16A4…4342` as described above), a TUF layout in `fs-catalog` (CI keys for targets/snapshot/timestamp, weekly re-signing of timestamp),
TUF for the release files themselves (today: OpenPGP signature plus the sha256 in the signed catalog), the built-in root.

## Update hint in the programs (decision, provisional, 2026-11-08)
Crate `fs-packages-client`: `update_hint("fs-tasks") -> Option<UpdateHint{program, from, to}>` (and `.sentence()`). It reads what the store's
background check wrote (`updates.toml`) and the person's `notify` setting (`settings.toml`); it never downloads and never fails a
program (a missing or unreadable file means no hint). A program calls it once at start (a plain notice with the sentence; the
store opens with the program's `fs-packages` command). Why a file and not `store.capnp`: no process has to run, and the server cannot know its
callers yet (ADR 0054); the same question can later go through the contract. Depend on it by Git tag:
`fs-packages-client = { git = "https://github.com/FreeSynergy/fs-packages", tag = "v0.0.N" }`.

## TUF publishing (2026-11-08)
The publisher is the tool `fs-tool-tuf-publish` (own repo `FreeSynergy-Net/fs-tool-tuf-publish`, on `tough` 0.24's editor); the copy `fs-packages-tuf-publish` that stood here is removed: its key writer was the weaker one (the tool refuses to overwrite keys or `root.json` and sets file modes). Directory layout it works on:
`catalog.xml`, `root.json` (trusted), `targets.pk8`, `snapshot.pk8`, `timestamp.pk8` (Ed25519, PKCS#8 DER); it writes `tuf/metadata/*.json` and
`tuf/targets/catalog.xml` (consistent snapshots off). Expiries: targets 90 days, snapshot 7, timestamp 1 (`--targets-days`, `--snapshot-days`,
`--timestamp-days`). Versions only go up: each run reads `tuf/metadata/{targets,snapshot,timestamp}.json` and writes version + 1. So every run
re-signs all three roles, which is also the renewal. `fs-tool-tuf-publish generate <dir> [--root-keys 3 --threshold 2 --root-days 365]`
makes `root-N.pk8`, the three role keys and a signed `root.json` (tests use the same function with throw-away keys in a temp dir; no key is ever committed).
6 tests: publish then `read_target` reads `catalog.xml`; an expired timestamp, a changed catalog and a foreign root are refused; a republish bumps versions.

Who holds which key:
- `root-*.pk8`: the user, offline (2 of 3), never on a server. `root.json` is also signed with OpenPGP `16A4...4342` (detached `root.json.asc`) and
  published; the store accepts a new root only when both agree (rotation check still to be built).
- `targets.pk8`, `snapshot.pk8`, `timestamp.pk8`: CI secrets of `fs-catalog` (`TUF_TARGETS_KEY`, `TUF_SNAPSHOT_KEY`, `TUF_TIMESTAMP_KEY`, base64 of the file).
- Re-signing: timestamp lives 1 day, so a daily scheduled run of `sign.yml` is needed (weekly is the limit for snapshot only). A mirror cannot keep an old state alive.

What the user must do once: `fs-tool-tuf-publish generate /safe/place` on an offline machine; move `root-*.pk8` to offline storage; put the three
role keys into the `fs-catalog` secrets and delete them locally; `gpg --detach-sign --armor root.json`; copy `root.json` (and `root.json.asc`) to
`fs-catalog/tuf/root.json` and `root.json` to `crates/fs-packages-cli/keys/tuf-root.json` (this switches the check on, see below).

Ready-to-use step for `fs-catalog`'s `sign.yml` (not committed there):
```yaml
on:
  schedule: [{cron: "17 3 * * *"}]   # daily: the timestamp expires after 1 day
  push: {branches: [main]}
jobs:
  tuf:
    runs-on: ubuntu-latest
    steps:
      - uses: actions/checkout@v4
      - run: cargo install --git https://github.com/FreeSynergy-Net/fs-tool-tuf-publish --tag <tag> fs-tool-tuf-publish
      - run: |
          cp tuf/root.json root.json
          printf %s "${{ secrets.TUF_TARGETS_KEY }}"   | base64 -d > targets.pk8
          printf %s "${{ secrets.TUF_SNAPSHOT_KEY }}"  | base64 -d > snapshot.pk8
          printf %s "${{ secrets.TUF_TIMESTAMP_KEY }}" | base64 -d > timestamp.pk8
          fs-tool-tuf-publish publish .
          rm -f targets.pk8 snapshot.pk8 timestamp.pk8 root.json
      - run: git add tuf && git commit -m "tuf: re-sign" && git push   # with the bot identity of sign.yml
```
Store side: `crates/fs-packages-cli/src/tuf.rs` uses `FS_PACKAGES_TUF_ROOT` if set, else the built-in root `crates/fs-packages-cli/keys/tuf-root.json`
(embedded by `build.rs` when the file exists at build time). **Not active until the project root exists:** the file is absent now, so a plain build
checks nothing. Once it exists every source must carry valid TUF metadata that signs its exact `catalog.xml` (a source without `tuf/metadata` is
refused, so metadata cannot be stripped).

## Install queue and servers (2026-11-08, user wish after the test)

- **Two halves of an install.** `plan` (verified catalog, which files), `download`, `check` (sum, signature) change nothing on the machine; `commit` installs. Several packages are one batch (Unit of Work): `prepare_all` runs the downloads side by side, `commit_all` installs when none is left. All rpm of a batch go into ONE `pkexec dnf install` (one password); tar.gz are unpacked one after the other. A failed download does not stop the others; its error stays on its card. A package added after the install step starts a new batch.
- **Window.** The model holds a list of jobs (one phase each); `take_commit` hands the ready jobs out once. Button "Update all (N)" shows only when updates wait; `fs-packages update --all` is one batch too.
- **Running servers.** `fs-<name> serve` never blocks an update: the store ends it (`Control.stop`, SIGTERM for an old one; never SIGKILL, see "Server and window"), waits up to 15 s, installs, starts the server again with the same options only when the install failed (Q0: after a good install the program's window starts the new one). A server that does not end in time keeps the update away ("still running"). Only processes of the same person are touched.
- **Open.** Window asks the program to "save the session and restart" through the update hint (ADR 0065 point 7); the real `pkexec dnf` path of a batch and the window itself are not tried by hand yet.

## Provisional decisions
- Versions are `major.minor.patch` with an optional pre-release `-alpha|beta|rc[.N]` (`~` accepted as in `AppStream`/rpm); a pre-release is older than its release. Anything else is skipped with a reason.
- Only one trusted fingerprint for now; sources may later bring their own keys, never replacing the built-in one.
- Texts a person reads (`words.rs`) come with the first frontend; the core only has English developer errors.
- Name of the program "Launcher" and crate names are provisional.

## State
Core traits and value types; rPGP adapter (now `fs-lib-signature`, built-in release key and the revoked key as files, tested with
generated test keys); TOML source list (`fs-packages-sources`); `words.rs`. 27 tests; `fs-packages-catalog` reads AppStream (4 tests); `fs-packages-engine` has `TarGz` (install to a root dir, atomic symlink switch, old version kept, escaping archive entries refused) and `ProcRunningCheck` (5 tests). `service::Installer` runs the whole chain (catalog signature, release file, sha256, release signature, `run_update`) over a `Fetch` trait; 4 tests with a fake verifier, so far not run with real keys. `net`: `HttpsFetch` (https only, 512 MiB cap) and `clone_catalog` (`gix`, depth 1, tested against a local repo). `fs-packages-cli` (binary `fs-packages`: `available`, `install`, `installed`; `FS_PACKAGES_ROOT` overrides `~/.local/share/fs-packages`) is the thin test front end; subcommands `sources [add|enable|disable|remove]`, `available [source]`, `install <name> [source]`, `update <name> [source]` (only if newer), `installed`; tried by hand against the local catalog, no automated CLI test yet. Self-update (step 3, done): the store is a package like any other; the switch of `current/<name>` is a symlink swap, so the running old executable is never overwritten, and `ProcRunningCheck` ignores the calling process (tested with a real running program). The new version starts at the next launch. Still open in step 3 (rest): `gix` fetch, HTTPS download, rpm via dnf/pkexec, self-update (atomic swap of the own executable). Contract moved to `fs-interfaces` (`schema/store.capnp`, no tag yet, waits for a review by a second agent); the server `fs-packages-server` is not built. Not built (older list): `gix`, real
installers, self-replacement of the executable, GUI/CLI, the capnp file, a `Command` trait (comes with remove),
key expiry checks and subkey rules in `fs-lib-signature` (provisional: a valid signature by the primary key or a public
subkey of a non-revoked trusted key counts), translation of `words.rs`, atomic write of the source file.

## Start page, job list, display names (Q3, 2026-11-10)

- Updates live on the start page (block "Updates" above the cards, with "Update all"), not in a menu entry: `StoreModel::update_rows`.
- Installing runs in the background (queue above); every job is one line of the job list (`job_lines`), nothing else is
  blocked; only an uninstall disables the buttons. Finished jobs go with "Clear finished".
- Display name: ONE function, `fs_packages_core::display_name(id, title)` (`names.rs`): the catalog `<name>` wins (an empty one, or one that still starts with `fs-`, counts as missing), else
  `fs-people` becomes `FreeSynergy.People`. `StoreModel::title` is what every window and sentence uses; `fs-...` stays
  for repository, package and command only.
- ADR 0066: the new view code (job list, update block) is the smallest possible and moves to `fs-components` with
  the rest of the render code (Thread R); no new Component was built here. Missing Components to ask for: a job list
  and an update list.
- Refresh: the catalogs are read on a worker thread outside the model lock (`begin_read`, `ReadTicket::read`,
  `finish_read`). An epoch counter goes up with every change of what is installed or of the sources; a read made under an
  older epoch is thrown away and read again, so an old read never undoes a newer change. One read at a time; the button
  shows "Reading...". Source commands in the window only ask for a read (`defer_refresh`).

## Folgepaket (after the releases, not done yet)
- (done, v0.0.11) Time limits: `CALL_LIMIT` (5 s) on connect, `Control.version` and `Control.stop` in `end.rs`, through `fs_interfaces::rpc::client::call_limited` (v0.0.18; the own `limited` is only a thin wrapper that turns `Fault::TimedOut` into an `io::Error`); a server that never answers is an error (`ServerNotEnded`), never a hang. Test: `a_server_that_never_answers_...`.
- `crates/fs-packages/src/main.rs` (`is_root`) uses `std::os::unix` without `cfg` (Windows port, later).
- `is_server_of` re-check on the found process right before SIGTERM.
- `wait_gone` also accepts a fitting new server on the socket (started by the window meanwhile).
- Test: the menu entry is not written for an empty `HOME`.
- Cosmetics.
- `socket_owner`/`terminate`/`end_server` stay in `end.rs` until `fs-interfaces` v0.0.19 offers a public `end_server`; then `end.rs` shrinks to a call.

## v0.0.11 (timeouts)
`fs-interfaces` v0.0.18 (`call_limited`); version 0.0.11 in all crates; `fs-components` v0.0.8 (Blinc `fs-blinc-3`).

## The store's own list of files (2026-11-12, user correction via strategy)
Which package a file belongs to is stored by the store itself, the same on every system; `rpm -qf`/`dpkg -S` are at most an
additional cross-check (`fs-packages owner`, only for a path that is none of ours), never required.
- **List:** `<root>/manifests/<name>.toml` (`fs-packages-sources::ManifestStore`, atomic write): schema, name, version, source,
  signer (fingerprint of the checked release signature, from `Prepared::signer`), `basis`, `recorded_at`, and per file `path`
  (inside the package, `/`), `hash` (`sha256:<hex>`, algorithm-prefixed like `blake3:<hex>` of the files program), `size`, `mode`.
  Written after a good tar.gz install by `record_install` (window and commands); rpm/deb get none (the package manager owns the files).
  Shaped to become an AS2 `Add` activity (`files` = object, `source` = origin, name/version/signer = instrument).
- **`fs-packages verify [name]`:** checks every file against its list; "changed" and "missing" are printed (red on a terminal) and the exit
  code is 1. Only our own installations. **`fs-packages owner <path>`:** package, version, source, signature, checksum and the level of
  proof (recorded at install / listed afterwards / changed / missing); a link into a package counts.
- **Migration:** an install without a list gets one at the first `verify`, made from the tree on disk and marked `retroactive`
  (it cannot see changes made before; always shown as "not the original").
- Removing a package forgets its list. Not done yet: the install/update/remove activity log (history), per-file list for rpm/deb,
  the sha256 of the release file itself in the list, `blake3`.

## Storefront, variant B (frontend-store, 2026-11-12)
The window is a launcher-like storefront after the references in `.scratch/frontends/vorbilder-store/` (ArtCraft Launcher for the
shape: grid or table, filter tabs with counts, sort, search; Flathub for the package page). Data first, then looks:
- **Data:** `PackageRow` carries `details` (`fs_packages_core::Details`: size, release date, changes per version, origin, trust level, `prerelease` = `<release type="development">`, shown as the badge "Pre-release" / "Vorabversion", never filtered; not on the wire yet,
  capabilities, pictures with a clear licence, description as text or wiki block) and `native` (rpm/deb offered). Everything the catalog
  does not say is shown as "unknown", never guessed. Capabilities (offers, needs, can use) are kept apart from rights; each need is
  answered by the resolver of the core (one provider, a choice, or nobody).
- **Model (pure, tested):** `model/front*.rs`: `Layout`, `Tab`, `Sort`, `Section` (start page or one kind), `nav()` (a kind with no package is
  locked with its reason; servers and icon sets are locked "Coming soon": the catalog has no such kind), `listing()`, `table_rows()`,
  `start_blocks()`, `package_page()`, `capability_lines()`, and the question before any work (`ask_install`, `ask_update_all`,
  `ask_remove_preview`: the fixed steps of the store core in plain words, each with its risk look < open < start < install < system-wide and
  its actor; the system-wide step says that the person confirms the password).
- **View:** `view/front/`: `bar` (layout switch, refresh, update all; tabs, sort), `nav`, `list` (grid, table, start page), `page`, `preview`,
  `widgets` (icon button with tooltip, chip, badge), `styles`. Every clickable part is a tab stop that Enter and Space press; Escape closes
  the question, then the page, then goes to the start. Jobs run on workers as before (`view/job.rs`), nothing blocks.
- **Search:** the field is made once and kept; a key changes only its text, the list is narrowed when the typing pauses (180 ms), so the
  key-to-picture time stays that of any text field.
- **Sources:** the storefront has no source list of its own, only a footer line naming the sources "from the settings". The page
  `--view sources` (settings) stays for now because the typing test types into its field; it moves when fs-components has the settings mechanism.
- **Not built:** pictures are listed (caption, licence) but not loaded (needs the picture mirror and cache); the description of a wiki block is
  named, not loaded; "Recommended" is locked (the catalog has no field for it); no Server and Icon-set kinds.
- **Flags for pictures and tests:** `--layout`, `--section`, `--tab`, `--search`, `--open NAME`, `--preview NAME` (with `--demo`).
- Builds against `fs-components` branch `frontend-files` (icon set, `FieldSize`) through an untracked `.cargo/config.toml` patch; the
  committed `Cargo.toml` still names tag v0.0.8, so this branch builds only after the next fs-components tag.

## Craft look (frontend-store, 2026-11-12)
The store wears the **Craft** style of `fs-components-styles` (branch `theme-craft` of fs-components): dark, square corners, 1 px lines,
tiles that share their lines, small capitals in JetBrains Mono (SIL OFL 1.1, shipped with `fs-components-render`), white square buttons.
The store only chooses it (`fs_components_render::use_style(Some(StyleId::Craft))` in `gui.rs`) and puts the `craft-*` classes on its
elements; the numbers are in `fs-components-styles/CRAFT-MEASUREMENT.md` (measured on the public pictures of the ArtCraft Launcher).
- Pieces: numbered tiles (the number box and the second half of the name take the accent of the package, chosen by a hash of its name),
  section titles `01 / PROGRAMS`, joined filter tabs, the white `UPDATE TO 0.2.0` / `INSTALL` / outline `OPEN` buttons with the three dots,
  progress in the tile (phases, not bytes; pause and cancel are visible and locked: ADR 0066), footer `CHECKED 3 MIN AGO ... INSTALLING AS TAR.GZ`.
- `--look standard` gives the platform theme (the Craft classes then do nothing). The typing test runs with it: the shared test judges
  glyphs as dark ink on a light ground and finds the caret by blinking; with the white-on-dark Craft look it reads the (correct) text
  as wrong. Need to `fs-release`: a polarity check. The text field is the same widget in both looks (checked by eye on the Craft picture).
- Demo flags for pictures: `--job NAME:waiting|verified|installing` shows a running tile.

## Version 0.0.12: on fs-components v0.0.11 and fs-interfaces v0.0.19 (lift, 2026-11-12)
Builds directly on `fs-components` v0.0.11 and `fs-interfaces` v0.0.19 (Blinc `fs-blinc-3.1`). **Handoff note: regenerate `Cargo.lock` after the tags
`fs-components` v0.0.11 and `fs-interfaces` v0.0.19 are pushed** (the lock here was made from the local tags: `fs-components` v0.0.11 = 0960ad8,
`fs-interfaces` v0.0.19 = 90e62c3, one source each). No `[patch]`, no local path: the Craft building blocks (`fs-components-widgets::craft`), the
Craft style and the theme adapter (`fs_components_render::use_style`) come from v0.0.11.
- **Contains:** the storefront (variant B, Craft) and the compact window (variant C, `--variant c`), the catalog facts (`Details`, trust level, capabilities,
  pictures with a licence), the resolver, `fs-packages owner` and `verify` with the own file list, the engine's cancel and progress, no second start while a job
  runs, the reason for a locked Open (DE+EN), the warning lines in the question before an install, empty blocks as one line.
- **Wire:** `fs-packages-server` writes the new `Package` fields of `store.capnp` (@7 to @18: size, released, releases, origin, trust, provides/requires/recommends,
  iconSha256, pictures, description). What the catalog does not say stays at the contract's default (0, empty), so a reader shows "unknown", and a package known only
  from the register carries none of it. Capability names are written as the catalog gives them; the window checks them against `fs_interfaces::capabilities`
  (one list, no copy) and shows an unknown name as it is.
- **Not in the lift:** the Breeze style (`theme-breeze`, not in fs-components v0.0.11): variant C wears the platform theme until the style exists there (request to the
  shared layer); pause of a running job (the engine has no pause); real bytes only for downloads over HTTPS (a `file://` source reports once).

### Review follow-ups of 0.0.12
- **Reinstall of an existing version folder:** the folder is trusted only when it is exactly what the archive holds; the archive is unpacked beside it and compared (same files, same
  checksums, no stranger), else the new tree takes its place in two renames (no moment without a complete tree) and the old one is removed. So the list written after an install
  (`Basis::Installed`) always describes the archive's content, never a found tree.
- **`verify`:** content, type (a link is not a regular file), permission bits (setuid, setgid and sticky never allowed), unreadable, missing; strangers in the folder are `extra`
  (a warning, exit 0). The others make exit code 1.
- **One install at a time:** `PackageLock` (a lock file `locks/<name>.lock` below the store root, `flock`) around the unpacking and switching of a tar.gz install, so the window, a command and
  the timer cannot install the same package at once; it goes away with the process. Boundary: removals and rpm/deb installs take no such lock (the package manager has its own).
- **List files:** written with a temporary name of their own, flushed, renamed, and the folder flushed.
- **Signature wording:** "Maker + mirror (catalog)": the maker's signature is as the signed catalog says; the store checks our key itself.

## Catalog format 2 reader (0.0.13)
- **A kind is never an error.** `fs:kind` is read into `Kind` (program, frontend, component, theme, server, icon-theme, else `Unsupported` with the text kept). A kind this store does not install, or an
  `fs:min-store` above the crate version, gives a `CatalogEntry` with `locked: Some(reason)`: read tolerantly (no release file needed, version `0.0.0` when none), never downloaded. Evidence before the change:
  `entry()` returned `Err((id, "unknown fs:kind"))` and `parse_catalog` pushed it to `Catalog.skipped`, so only that entry was lost and the catalog and the other packages loaded; it was not shown as locked.
  Locked entries are refused by the engine (`plan`), the model (`begin_job`, `ask_install`) and the buttons. A server/icon-theme entry may enter the real catalog once a store with this reader is released.
- **Language** is a Strategy over the variants of an element (`fs_packages_core::language::pick`), the catalog reader takes the list of preferred languages (`parse_catalog_in`), the window passes
  `language::preferred()`. The engine and the commands keep reading English (they show no catalog texts).
- **Wire:** only what `store.capnp` v0.0.19 can say goes out. `split_for_wire` reports the kinds it cannot say as `skipped` instead of writing a wrong kind.
- **Locked offers in the commands:** `install X` and `update X` with a locked package fail (exit not zero, `locked::outcome`); `update --all` skips it with a note. `check`, `background` and `update --all`
  fetch a signed catalog from a Git source, so only the decision (`locked::outcome`) has a test, not the commands end to end; the filtering in `check` and `background` (`CatalogEntry::installable`) is untested. Known limit.

## Reload, messages, the one confirmation, navigation (0.0.16)
- **Reload** (`model/refresh.rs`, `model/fetch.rs`, `view/job.rs::start_refresh`): the window reads on a worker thread (ticket, `fetch`, `finish_read`) under an epoch counter. `fetch` catches a panic of the backend and returns it as a *broken* read: nothing is taken over, `Problem::Backend(READ_BROKEN)` is told, `running` is reset, so the button never stays dead. `apply_listing` keeps the old offers of a source that is `unreadable` and of a listing that failed as a whole (a failed reload never empties the window). Tests: `tests/reload_notices.rs` (changing catalog, source down, catalog read fails, panic; each with a counter-proof).
- **Reload button:** `cell_button` with `Glyph::Reload` (freedesktop `view-refresh`), no label; tooltip `words_msg::reload_tip` / `reload_busy`.
- **Messages** (`model/notices.rs`, `view/notices.rs`): `NoticeBoard` is made from the problems at each draw (`sync_notices(now)`), the time is an argument (fake time in tests). `Severity::Info` shows `INFO_SECONDS` (6), `Severity::Error` `ERROR_SECONDS` (20); `close_notice(id)` hides one; `notice_history()` keeps all (max 100) and is shown by `View::Messages` (menu Packages > Messages). `release()` at every new read makes a failure that repeats a new message. The view asks for a new drawing when the next message runs out (one timer per expiry).
- **One confirmation:** the question (`Preview`) is the confirmation: `facts` (source, size, rights) and `notice` (the password of the system is asked next, only when the install goes through rpm/deb: `model/front_facts.rs`), confirm button `Preview::confirm_label()` ("Install now" / "Update now"). `confirm()` of the view starts the jobs at once; the test `the_question_is_the_one_confirmation...` asserts that nothing asks after `take_preview`.
- **Navigation:** `NavEntry.count` is `Option<usize>`: Start has none (an overview: updates, new, not-supported entries; `start_blocks` has no per-kind blocks), every other entry counts what `listing()` shows in its section (`front.rs::every_section_counts...`). `section_title()` names the kind in the list header. Not-supported kinds appear only on the start overview.
- **Wording:** frontend, never "face" (menu View > Frontend). The internal type `fs_packages_sources::Face` and the settings key `face` keep their name for saved settings (open: rename with an alias).

## Frontends (0.0.14; the code says `Face`)
- **What a frontend is.** `fs_packages_sources::Face` (`Storefront` = variant B, `Compact` = variant C), part of `Settings` (`settings.toml`, field `face`, default `Storefront`). It is a layout; the shared surface (`view::shell`) reads it
  from the model at every draw (`StoreModel::face()`), so the menu changes it without a restart. `Face::ALL` is the list the View menu is made from: a face that is not built is not listed.
- **Choice and override.** `StoreModel::set_face` (menu, `Command::Face`) clears the command-line override, sets the face, saves with the other settings (atomic write, `Settings::save`). `--variant` calls `override_face`: it wins and is never saved.
  A settings file that cannot be parsed is the existing path: warning (problem line), default settings. An unknown `face` value (a newer store) is the default face and the rest of the file is kept (custom `Deserialize`).
- **Menu.** `view::menus(face, lang)` builds the menus (View: one entry per face, "●" on the worn one, DE+EN in `words_lang`); the handler puts the menus in again after a face command so the dot moves. Test: `tests/face.rs` (entries, click
  through `AppWidget::choose`, saved file, override, broken and foreign file).
- **Look.** `use_style` of fs-components-render is "once at the start": the Craft look for the Storefront and the platform theme for the Compact face are chosen from the face at the start. A face chosen in the menu keeps the running look until
  the next start. Not verified by eye here (no window): only the layout switch and the file are tested.
- **Locked entries.** `lock_reason` keeps the wanted version in the reason (`needs store X.Y.Z`, `NEEDS_STORE`); `card_text::install_blocked` turns it into the sentence of the language. Locked for any installable kind (program too).
- **Dependencies:** `fs-components` v0.0.13 (c97eca0), `fs-interfaces` v0.0.19, Blinc `fs-blinc-3.1#cf925af1`. The lock was regenerated by `cargo check` after the tag change (`cargo update -p` does not run through `build-slot.sh`: it rejects `-j`).

## Commands follow the active form (0.0.15)

- **Bug (0.0.14 and before):** `link_facets` looked into `current/<name>/` first and `/usr/bin` second, so a package that was unpacked once (tar.gz 0.0.2) and later installed as rpm (0.0.7) kept its commands on the old unpacked program; `installed.toml` said 0.0.7, the person started 0.0.2.
- **The form is decided by the version just installed** (`after.rs`, same rule as `record_install`): `packages/<name>/<version>` exists → unpacked (`Form::Unpacked`, links through `current/<name>`); else the package manager owns the program (`Form::System`, links to `/usr/bin/<name>` or `<name>-app`). `settle_install` now takes the version.
- **tar.gz → rpm/deb cleans up (`retire.rs`):** links into `current/<name>`, the `current/<name>` link, the folders below `packages/<name>/` and the list of files are removed. Everything below `packages/<name>/` is the store's own place; a version folder that has a list and holds a file not in it stays (with the list) and is reported, a version folder without a matching list is removed as a whole (no foreign-file check possible). A name from `installed.toml` that is empty, `.`, `..` or has a path separator removes nothing. The form is decided only by `packages/<name>/<version>`: tar.gz and rpm of the same version at once count as unpacked. `relink` changes nothing (and says so) when the register's version is neither unpacked nor found in the system folder, so it never removes the only installation. Other packages and commands of other people are never touched (test with counter-test).
- **`fs-packages verify [name]`** also compares every command of the register (package and facets) with `installed.toml` (`check_links`): a link into `current/<name>` that resolves to another version than the register (or to nothing, because the package is an rpm now), a link into the system folder while the unpacked form is active, or a link to a file that is gone. Exit code is not zero; the message names the command, what it starts, what the register says and the repair `fs-packages relink <name>`.
- **`fs-packages relink [name]`** redoes the follow-up of the install from the register (facets, menu entries, retire) for the active form. Not verified against a real dnf here: the rpm side is tested with a folder standing in for `/usr/bin`.

## Lift to fs-components v0.0.23 (0.0.17)
- **Dependencies:** `fs-components` v0.0.23 (57ddfd3; was v0.0.13), `fs-interfaces` v0.0.19 and Blinc `fs-blinc-3.1#cf925af1` unchanged. Only `crates/fs-packages-app/Cargo.toml` names fs-components; the lock was updated with `cargo update -p fs-components`. No source file changed: the API changes between v0.0.13 and v0.0.23 do not touch what the store uses.
- **Not used yet:** the new blocks (license dialog, confirm dialog, toast, switch, segmented) wait for the software pilot, stage 3.
- **Only visible effect:** Craft uses the system mono font when JetBrains Mono is not installed (fs-components 0.0.23, 16b: mono list); text about 1 px lower, layout and colours the same.
- **CI:** fs-release pinned to v0.0.9 (`6ebd3f8`) in `check.yml`, `release.yml` and `typing-test.yml`.

## Catalog fetch (P0)
`fs_packages_engine::with_clone` is the one way to read a source: lock (thread mutex + `flock` on `<root>/sources/.lock`), clone into `sources/.clone-tmp-<pid>-<time>-<n>`, atomic rename to `sources/work-<hash>` (old state removed afterwards, so an abort keeps it), read inside the lock. `CatalogCache` keeps the verified catalog in memory (10 minutes; the CLI per process, the window per session; the refresh button forgets). Named limits: the lock is advisory (a program that ignores it is not stopped); a killed read leaves a folder until the next read sweeps it after 15 minutes.

## Launcher log (0.0.20, 0.0.21)
`ProcessLauncher::start` spawns the program directly (`process_group(0)`, stdin null). Since 0.0.21 stdout and stderr are the write end of a pipe (`std::io::pipe`); the read end is the stdin of a second child, the **log pump**: this program itself, `fs-packages log-pump <log>` (`launch_pump`). The pump keeps the last 64 KB (`LOG_MAX`) of what it reads in memory and in the file (while the file is shorter it appends at the known position, then it rewrites the whole tail in place, so the length never exceeds the limit and never shrinks during a rewrite; since 0.0.22 the rewrite is bundled: at most every 100 ms (`REWRITE_EVERY`, waited for with `poll` on the pipe so a burst followed by silence is still written) or every 16 KB of new bytes (`REWRITE_BYTES`), and at the end of the input, because a program printing line by line made it rewrite 64 KB for every line); it ends at EOF, i.e. when the last writer of the pipe is gone, so it outlives the store and the starting process. A write error never stops the reading (a program that writes into a pipe nobody reads blocks or dies). The path of the running file may read `... (deleted)` after a self-update; the suffix is stripped (the file at that path is the newer version, which knows the pump).

Why a process and not a limit (decision 0.0.21): (a) `RLIMIT_FSIZE` in `pre_exec` limits every file the program writes, not only its log, and the default action of SIGXFSZ ends the program (ignoring it turns the limit into EFBIG, which a Rust `println!` turns into a panic): not harmless. (b) a reader thread in the store stops with the store, and the program then dies of EPIPE/SIGPIPE: not harmless either. (c) rotation at the next start does not limit anything while the program runs. The pump is the simple honest solution. Limits: one extra small process per started program; a store whose own binary is gone cannot start a pump (the tile says "log unwritable", the program starts without output).

`launch_log` holds the pure helpers (name reduced to `[a-z0-9-]`, state folder, 0700 folder checked with `symlink_metadata`, 0600 file opened with `O_NOFOLLOW` (`libc`, Unix), `last_lines` without control characters). `launch_watch` runs one thread per program: it polls `try_wait` for 3 s; a non-zero end is a `LaunchReport::Failed` (code + last 10 lines), a zero end `EndedAtOnce`; at 8 s (`HANG_AFTER`) it asks the sign-of-life probe (`launch_life`: `/proc/<pid>/maps` of the own child and its children for wayland/xcb/X11/vulkan/EGL/GL libraries; `None` where it cannot read) and reports `NoSignOfLife` once (and `SignOfLife` when it changes). The reports have stable codes (`LaunchReport::code`) with parameters; the words are en/de in `words_launch`. `Running` is the registry of the children the store started, by command; `Launcher::stop` ends only such a child through its `Child` handle (never by name, no `pkill`). The reports go through a queue that the window empties at each drawing (`StoreModel::sync_launch`, with a redraw callback); the card carries `launch_note`, `log_available` and `can_stop`, shown by the tile, the package page and the compact variant. Append mode is gone: only the pump writes the file. `open_url` (xdg-open) still uses `setsid -f` and has no log.

Known limits of 0.0.21: the sign of life is a heuristic of the loaded libraries (Linux only; a program that is linked to the libraries from the start is never flagged; a program that waits before it loads them is flagged even if it is working); the store does not see windows of other programs; a start that blocks before it creates the socket is told only by this probe.

Known limits of 0.0.22 (stated by the review of 0.0.21): the hint "no sign of life" is given after 8 s to a program that has no display libraries at all (a terminal program, a server) though it works; "Stop it" ends only the direct process the store started (`Child::kill` on its own handle), not children that a starter script started from it. If `spawn` of the program fails after the pump was started, the pump is picked up (`wait`, in a thread of its own) and ends at EOF; it is not left a zombie until the store ends.

## Card cache (0.0.22)
`StoreModel::cards_shared()` keeps the cards between draws. The cards are a function of the model state and the language, never of the window size: the key is a hash of the Debug text of everything a card is made of (rows of the catalog and the installed programs, offers, jobs, problems, the marks, hover/selection/confirm/removing, the notes and logs of started programs, the time the catalog was read) and of the language (`FS_LANG`, `LANG`). A change of any of these computes the cards again; a resize frame changes none. The filter text (search) is not part of it: `listing()` filters after the cards. Not part of the key: what the backend answers by itself (`icon_path`, `system_format`): the icon folder changes only with a listing (it is read again then, and the rows change), the format never changes in a process (`EngineBackend` asks `rpm -qf` / `dpkg -S` once). Why: the profile of 0.0.21 found 8.5 ms per card, all of it a `rpm -qf` process started for every card (`backend.system_format()`); see CHANGELOG.
