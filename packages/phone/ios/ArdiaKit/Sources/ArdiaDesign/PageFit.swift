import CoreGraphics

public enum PageFit {
  public static func fits(contentHeight: CGFloat, viewHeight: CGFloat, zoomScale: CGFloat, minimumZoomScale: CGFloat) -> Bool {
    guard contentHeight > 0, viewHeight > 0 else { return false }
    guard zoomScale <= minimumZoomScale + 0.01 else { return false }
    return contentHeight <= viewHeight + 1
  }

  public static func viewportBottomInset(fitted: CGFloat, fits: Bool) -> CGFloat {
    fits ? max(fitted, 0) : 0
  }
}
