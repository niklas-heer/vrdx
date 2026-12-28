{
  lib,
  rustPlatform,
  versionCheckHook,
}:

let
  manifest = (lib.importTOML ../Cargo.toml).package;
in
rustPlatform.buildRustPackage {
  pname = manifest.name;
  inherit (manifest) version;

  # Only what the build reads, so website or media changes do not rebuild vrdx.
  src = lib.fileset.toSource {
    root = ../.;
    fileset = lib.fileset.unions [
      ../Cargo.toml
      ../Cargo.lock
      ../src
      ../tests
      ../web
      ../docs
      ../.agents/skills/vrdx
      ../assets/logo.svg
      ../README.md
      ../mise.toml
      ../rust-toolchain.toml
    ];
  };

  cargoLock.lockFile = ../Cargo.lock;

  # CI runs the full suite; the package build only proves the binary starts.
  doCheck = false;
  doInstallCheck = true;
  nativeInstallCheckInputs = [ versionCheckHook ];

  meta = {
    inherit (manifest) description;
    homepage = manifest.repository;
    license = lib.licenses.mit;
    mainProgram = "vrdx";
    platforms = lib.platforms.unix;
  };
}
