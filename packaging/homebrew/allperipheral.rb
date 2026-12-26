class Allperipheral < Formula
  desc "Configure keyboards, mice and headsets of many brands from a local web page"
  homepage "https://github.com/IvelianK/AllPeripheral"
  url "https://github.com/IvelianK/AllPeripheral/archive/refs/tags/v0.1.0-alpha.5.tar.gz"
  sha256 "c5682d921f1b8d70039577b6411a91d933e4dc31e99185ff9235539cd60e144a"
  license all_of: ["GPL-3.0-or-later", "GPL-3.0-only"]

  depends_on "rust" => :build

  def install
    system "cargo", "install", *std_cargo_args
    pkgshare.install "linux/60-allperipheral.rules" if OS.linux?
  end

  test do
    # With no copy running, --quit has nothing to do and succeeds.
    system bin/"allperipheral", "--quit"
  end
end
