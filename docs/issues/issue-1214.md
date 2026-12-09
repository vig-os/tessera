---
type: issue
state: open
created: 2026-12-08T20:47:21Z
updated: 2026-12-08T22:43:03Z
author: gerchowl
author_url: https://github.com/gerchowl
url: https://github.com/vig-os/tessera/issues/1214
comments: 0
labels: none
assignees: none
milestone: none
projects: none
parent: none
children: none
synced: 2026-12-09T14:14:19.898Z
---

# [Issue 1214]: [Darwin build: tessera-py-lib postInstall hardcodes lib_native.so](https://github.com/vig-os/tessera/issues/1214)

On aarch64-darwin the flake output `packages.aarch64-darwin.wheel` (and transitively `wheel-import` check) fails because tessera-py-lib's `postInstall` only copies `target/release/lib_native.so`, but `rustc` on darwin emits `lib_native.dylib`:

```
installing /nix/var/nix/b/51rsiiqh1qflzyky3q6agsrlxw/source/target/release/lib_native.dylib in postBuildInstallFromCargoBuildLogOutTemptK5/lib
...
cp: cannot stat 'target/release/lib_native.so': No such file or directory
error: Cannot build '/nix/store/zsxzwi2pg051jh5cy1f94n5dhbpdis85-tessera-wheel-0.1.0a1.drv'.
```

The offending derivation is at flake.nix:680-683 of v0.1.0-alpha.9 (same on dev as of today):

```nix
tessera-py-lib = craneLib.buildPackage (commonArgs // {
  ...
  postInstall = '''
    mkdir -p $out/lib
    cp target/release/lib_native.so $out/lib/_native.so
  ''';
});
```

A patch that unblocks darwin consumers (without touching the `cp39-abi3-linux_<arch>` wheel tag, which is a separate follow-up):

```nix
postInstall = let ext = if pkgs.stdenv.hostPlatform.isDarwin then "dylib" else "so"; in '''
  mkdir -p $out/lib
  cp target/release/lib_native.${"\${ext}"} $out/lib/_native.so
''';
```

(or probe for either file). The downstream wheel loads `tessera/_native.so` regardless of host OS since Python just dlopens by filename and the file is already renamed in the postInstall.

Hit this while packaging tessera into vig-os-adjacent flake MorePET/hep-nix (sicr analysis stack) — python-hep's darwin consumer needs the wheel too.

Repro: `nix build github:vig-os/tessera/v0.1.0-alpha.9#wheel --system aarch64-darwin`.
