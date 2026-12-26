class Allperipheral < Formula
  desc "Configure keyboards, mice and headsets of many brands from a local web page"
  homepage "https://github.com/IvelianK/AllPeripheral"
  url "https://github.com/IvelianK/AllPeripheral/archive/refs/tags/v0.1.0-alpha.7.tar.gz"
  sha256 "8508c75e18c464cd3d5f1d87e377bb4aae372112ce6d26b842a742422c1a31be"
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
