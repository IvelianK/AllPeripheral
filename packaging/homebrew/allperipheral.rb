class Allperipheral < Formula
  desc "Configure keyboards, mice, headsets and controllers from a local web page"
  homepage "https://github.com/IvelianK/AllPeripheral"
  url "https://github.com/IvelianK/AllPeripheral/archive/refs/tags/v0.1.0-alpha.10.tar.gz"
  sha256 "987a83af18a9447f782de2982fac95bdf00061d81dccd6b753f3c72a4b5b47da"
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
