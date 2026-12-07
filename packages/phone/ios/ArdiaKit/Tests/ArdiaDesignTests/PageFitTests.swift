import ArdiaDesign
import Testing

struct PageFitTests {
  @Test func `a page no taller than the web view fits, so its fixed footer is laid out above the bar`() {
    #expect(PageFit.fits(contentHeight: 844, viewHeight: 844, zoomScale: 1, minimumZoomScale: 1))
    #expect(PageFit.fits(contentHeight: 769, viewHeight: 844, zoomScale: 1, minimumZoomScale: 1))
    #expect(PageFit.viewportBottomInset(fitted: 75, fits: true) == 75)
  }

  @Test func `a page that scrolls keeps the full viewport so the bar can collapse over it`() {
    #expect(!PageFit.fits(contentHeight: 2400, viewHeight: 844, zoomScale: 1, minimumZoomScale: 1))
    #expect(PageFit.viewportBottomInset(fitted: 75, fits: false) == 0)
  }

  @Test func `a fitted page stays fitted once its viewport shrinks above the bar, so the inset never flips back and forth`() {
    #expect(PageFit.fits(contentHeight: 804, viewHeight: 844, zoomScale: 1, minimumZoomScale: 1))
    #expect(PageFit.fits(contentHeight: 769, viewHeight: 844, zoomScale: 1, minimumZoomScale: 1))
  }

  @Test func `a page zoomed in past its minimum scale scrolls and is not fitted`() {
    #expect(!PageFit.fits(contentHeight: 800, viewHeight: 844, zoomScale: 2, minimumZoomScale: 1))
  }

  @Test func `an empty or unlaid-out page is not fitted and no inset is reserved without a bar`() {
    #expect(!PageFit.fits(contentHeight: 0, viewHeight: 844, zoomScale: 1, minimumZoomScale: 1))
    #expect(!PageFit.fits(contentHeight: 800, viewHeight: 0, zoomScale: 1, minimumZoomScale: 1))
    #expect(PageFit.viewportBottomInset(fitted: 0, fits: true) == 0)
    #expect(PageFit.viewportBottomInset(fitted: -4, fits: true) == 0)
  }
}
