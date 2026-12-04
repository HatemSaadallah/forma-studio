# Template: the release workflow replaces @VERSION@ and attaches the result
# (forma-studio.rb) to each GitHub release.
class FormaStudio < Formula
  desc "HyperFrames-style 3D video studio and CLI on a watertight pure-Rust 3D kernel"
  homepage "https://github.com/HatemSaadallah/forma-studio"
  version "@VERSION@"
  license "GPL-3.0-or-later"

  on_macos do
    if Hardware::CPU.arm?
      url "https://github.com/HatemSaadallah/forma-studio/releases/download/studio-v@VERSION@/forma-studio-@VERSION@-macos-aarch64.tar.gz"
    else
      url "https://github.com/HatemSaadallah/forma-studio/releases/download/studio-v@VERSION@/forma-studio-@VERSION@-macos-x86_64.tar.gz"
    end
  end

  on_linux do
    url "https://github.com/HatemSaadallah/forma-studio/releases/download/studio-v@VERSION@/forma-studio-@VERSION@-linux-x86_64.tar.gz"
  end

  def install
    bin.install "forma-studio"
    bin.install "forma" if File.exist?("forma")
    bin.install "forma-mcp" if File.exist?("forma-mcp")
  end

  test do
    assert_match version.to_s, shell_output("#{bin}/forma-studio --version")
  end
end
