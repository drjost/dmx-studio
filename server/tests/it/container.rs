// The container image as a release target (US-880). Docker is not needed:
// these tests read the files that build, start and document the image; the
// release workflow itself starts the image before it pushes it (TC-360).

use std::path::Path;

fn file(path: &str) -> String {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
    std::fs::read_to_string(root.join(path))
        .unwrap_or_else(|e| panic!("{path}: {e}"))
        .replace("\r\n", "\n")
}

fn dockerfile() -> String {
    file("docker/Dockerfile")
}

/// The block of the job `name` in the release workflow.
fn job(name: &str) -> String {
    let workflow = file(".github/workflows/release.yml");
    let start = workflow
        .find(&format!("\n  {name}:\n"))
        .unwrap_or_else(|| panic!("no job {name}"));
    workflow[start + 1..]
        .lines()
        .enumerate()
        .take_while(|(i, l)| *i == 0 || l.is_empty() || l.starts_with("    "))
        .map(|(_, l)| l)
        .collect::<Vec<_>>()
        .join("\n")
}

fn assert_all(text: &str, parts: &[&str]) {
    for part in parts {
        assert!(text.contains(part), "missing {part:?}");
    }
}

// @req US-880, NFR-140, FR-1570
#[test]
fn the_release_builds_one_image_for_both_platforms_and_pushes_it() {
    // One job per platform on a runner of that platform (ADR-0180, amendment
    // of 2026-12-29), each pushing its image by digest.
    let image = job("image");
    assert_all(
        &image,
        &[
            "needs: binaries",
            "packages: write",
            "{ arch: amd64, program: linux-x86_64, os: ubuntu-24.04 }",
            "{ arch: arm64, program: linux-aarch64, os: ubuntu-24.04-arm }",
            "ghcr.io/drjost/dmx-studio",
            "push-by-digest=true",
            // imagetools create refuses index annotations otherwise.
            "oci-mediatypes=true",
        ],
    );
    assert!(!image.contains("cargo "), "the image job compiles nothing");
    // The index over both digests carries the version and latest.
    let index = job("image-index");
    assert_all(
        &index,
        &[
            "needs: image",
            "packages: write",
            "pattern: digest-*",
            "imagetools create",
            "for arch in amd64 arm64",
            "-t \"$IMAGE:$version\" -t \"$IMAGE:latest\"",
        ],
    );
    assert!(job("release").contains("needs: [binaries, image, image-index]"));
}

// @req US-880, NFR-140, FR-1570, FR-1571
#[test]
fn the_image_is_debian_slim_with_tini_and_the_release_program() {
    let dockerfile = dockerfile();
    let bases: Vec<&str> = dockerfile
        .lines()
        .filter(|l| l.starts_with("FROM "))
        .collect();
    assert_eq!(bases, ["FROM debian:trixie-slim"]);
    assert_all(
        &dockerfile,
        &[
            "--no-install-recommends tini",
            "rm -rf /var/lib/apt/lists/*",
            "COPY --chmod=0755 ${TARGETARCH}/dmx-studio /usr/local/bin/dmx-studio",
        ],
    );
    assert!(!dockerfile.contains("cargo "), "no compile step");
}

// @req US-880, FR-1572, FR-1573
#[test]
fn the_show_lives_on_the_data_volume_of_an_unprivileged_user() {
    assert_all(
        &dockerfile(),
        &[
            "--gid 1000",
            "--uid 1000",
            "chown 1000:1000 /data",
            "ENV DMX_STUDIO_SHOW=/data/dmx-studio-show.db",
            "VOLUME /data",
            "USER 1000:1000",
            "EXPOSE 8080/tcp",
        ],
    );
}

// @req US-880, FR-1574
#[test]
fn the_image_holds_the_licence_files() {
    let dockerfile = dockerfile();
    assert!(dockerfile.contains("/usr/share/doc/dmx-studio/"));
    let copy = dockerfile
        .lines()
        .find(|l| l.contains("THIRD_PARTY_LICENSES.txt"))
        .expect("copies the notices");
    assert_all(
        copy,
        &["${TARGETARCH}/LICENSE", "${TARGETARCH}/README.adoc"],
    );
}

// @req US-880, FR-1575
#[test]
fn the_image_and_its_index_carry_the_oci_labels() {
    for (job_name, option) in [
        ("image", "--label"),
        ("image-index", "--annotation \"index:"),
    ] {
        let text = job(job_name);
        for label in [
            "source",
            "version",
            "licenses",
            "revision",
            "title",
            "description",
        ] {
            assert!(
                text.contains(&format!("org.opencontainers.image.{label}=")),
                "label {label} in {job_name}"
            );
        }
        assert_all(
            &text,
            &[
                "https://github.com/drjost/dmx-studio",
                "licenses=MIT",
                "title=dmx-studio",
                option,
            ],
        );
    }
}

// @req US-880, FR-1577
#[test]
fn tini_passes_the_stop_signal_to_the_server() {
    assert!(
        dockerfile().contains(r#"ENTRYPOINT ["/usr/bin/tini", "--", "/usr/local/bin/dmx-studio"]"#)
    );
}

// @req US-880, FR-1579
#[test]
fn every_platform_image_is_started_before_the_push() {
    // Each platform job starts its image on its own runner before it pushes.
    let image = job("image");
    let start = image
        .find("smoke-image.sh \"dmx-studio:smoke-${{ matrix.arch }}\" \"$platform\"")
        .expect("the image is started");
    let push = image.find("push=true").expect("push");
    assert!(start < push);
    assert!(image.contains("platform=\"linux/${{ matrix.arch }}\""));
    assert_all(
        &file(".github/scripts/smoke-image.sh"),
        &[
            "set -euo pipefail",
            "--network host",
            ":/data",
            "http://127.0.0.1:8080/",
            "<title>dmx-studio</title>",
            "SECONDS + 60",
            "exit 1",
        ],
    );
}

// @req US-880, NFR-140, FR-1573, FR-1576, FR-1578
#[test]
fn the_readme_says_how_to_run_the_image() {
    let readme = file("README.adoc");
    let start = readme.find("\n=== Docker\n").expect("section Docker");
    let rest = &readme[start + 1..];
    let section = &rest[..rest.find("\n== ").unwrap_or(rest.len())];
    assert_all(
        section,
        &[
            "docker run",
            "--network host",
            "network_mode: host",
            ":/data",
            "--restart unless-stopped",
            "restart: unless-stopped",
            "ghcr.io/drjost/dmx-studio",
            "Art-Net",
            "sACN",
            "mDNS",
            "address translation",
            "64-bit",
            "--install-autostart",
            "fallback Wi-Fi is not available",
            "http://<host>:8080",
            "8080/tcp",
            "6454/udp",
            "5568/udp",
            "5353/udp",
        ],
    );
}
