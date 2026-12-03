class FormaStudio < Formula
  desc "Agent-native 3D video studio, watertight pure-Rust CAD kernel, and multilingual TTS engine"
  homepage "https://github.com/HatemSaadallah/forma-studio"
  version "0.4.2"
  license "GPL-3.0-or-later"

  on_macos do
    if Hardware::CPU.arm?
      url "https://github.com/HatemSaadallah/forma-studio/releases/download/v0.4.2/forma-studio-0.4.2-macos-aarch64.tar.gz"
    else
      url "https://github.com/HatemSaadallah/forma-studio/releases/download/v0.4.2/forma-studio-0.4.2-macos-x86_64.tar.gz"
    end
  end

  on_linux do
    url "https://github.com/HatemSaadallah/forma-studio/releases/download/v0.4.2/forma-studio-0.4.2-linux-x86_64.tar.gz"
  end

  def install
    bin.install "forma-studio"
    bin.install "forma" if File.exist?("forma")
    bin.install "forma-mcp" if File.exist?("forma-mcp")
  end

  test do
    assert_match "forma-studio", shell_output("#{bin}/forma-studio --help")
  end
end
