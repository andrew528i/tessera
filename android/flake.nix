{
  description = "Tessera Android development environment";

  inputs = {
    nixpkgs.url = "github:NixOS/nixpkgs/nixos-unstable";
    flake-utils.url = "github:numtide/flake-utils";
    fenix = {
      url = "github:nix-community/fenix";
      inputs.nixpkgs.follows = "nixpkgs";
    };
  };

  outputs =
    {
      nixpkgs,
      flake-utils,
      fenix,
      ...
    }:
    flake-utils.lib.eachDefaultSystem (
      system:
      let
        pkgs = import nixpkgs {
          inherit system;
          config = {
            allowUnfree = true;
            android_sdk.accept_license = true;
          };
        };
        buildTools = "37.0.0";
        ndk = "30.0.16248370";
        android = pkgs.androidenv.composeAndroidPackages {
          platformVersions = [ "33" "37.0" "37.2" ];
          buildToolsVersions = [ buildTools ];
          includeNDK = true;
          ndkVersions = [ ndk ];
          includeEmulator = true;
          includeSystemImages = true;
          systemImageTypes = [ "google_apis" ];
          abiVersions = [ "x86_64" ];
        };
        sdk = "${android.androidsdk}/libexec/android-sdk";
        toolchain = fenix.packages.${system};
        rust = toolchain.combine [
          toolchain.stable.cargo
          toolchain.stable.rustc
          toolchain.stable.clippy
          toolchain.stable.rustfmt
          toolchain.targets.aarch64-linux-android.stable.rust-std
          toolchain.targets.x86_64-linux-android.stable.rust-std
        ];
      in
      {
        devShells.default = pkgs.mkShell {
          buildInputs = with pkgs; [
            android.androidsdk
            jdk21
            gradle_9
            gnumake
            nmap
            rust
            cargo-ndk
            cmake
            protobuf
            perl
          ];
          ANDROID_HOME = sdk;
          ANDROID_SDK_ROOT = sdk;
          ANDROID_NDK_HOME = "${sdk}/ndk/${ndk}";
          JAVA_HOME = pkgs.jdk21.home;
          GRADLE_OPTS = "-Dorg.gradle.project.android.aapt2FromMavenOverride=${sdk}/build-tools/${buildTools}/aapt2";
        };
      }
    );
}
