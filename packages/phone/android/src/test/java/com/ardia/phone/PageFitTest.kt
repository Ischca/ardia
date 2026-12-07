package com.ardia.phone

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class PageFitTest {
    @Test
    fun aPageNoTallerThanTheWebViewFitsAndClearsTheBar() {
        assertTrue(PageFit.fits(contentPx = 2400, viewPx = 2400, topPx = 0, obscuredBottomPx = 0))
        assertTrue(PageFit.fits(contentPx = 2100, viewPx = 2400, topPx = 0, obscuredBottomPx = 0))
        assertEquals(75.0, PageFit.bottom(obscured = 0.0, fitted = 75.0, fits = true), 0.0)
    }

    @Test
    fun aScrollingPageRunsUnderTheCollapsingBar() {
        assertFalse(PageFit.fits(contentPx = 6000, viewPx = 2400, topPx = 0, obscuredBottomPx = 0))
        assertEquals(0.0, PageFit.bottom(obscured = 0.0, fitted = 75.0, fits = false), 0.0)
    }

    @Test
    fun aFittedPageIsMeasuredAgainstTheHeightItHadBeforeTheRoomSoItNeverFlipsBack() {
        assertTrue("a 100vh page shrinks with the web view and still fits", PageFit.fits(contentPx = 2400 - 225, viewPx = 2400, topPx = 0, obscuredBottomPx = 0))
        assertTrue("a page a little shorter than the screen still fits once it can scroll the last few pixels", PageFit.fits(contentPx = 2300, viewPx = 2400, topPx = 0, obscuredBottomPx = 0))
        assertFalse(PageFit.fits(contentPx = 2410, viewPx = 2400, topPx = 0, obscuredBottomPx = 0))
    }

    @Test
    fun theTopBandAndABarThatNeverCollapsesShrinkTheHeightAPageMustFit() {
        assertTrue(PageFit.fits(contentPx = 2400 - 126 - 225, viewPx = 2400, topPx = 126, obscuredBottomPx = 225))
        assertFalse(PageFit.fits(contentPx = 2400 - 126, viewPx = 2400, topPx = 126, obscuredBottomPx = 225))
        assertEquals(75.0, PageFit.bottom(obscured = 75.0, fitted = 75.0, fits = true), 0.0)
        assertEquals(75.0, PageFit.bottom(obscured = 75.0, fitted = 0.0, fits = true), 0.0)
        assertEquals(75.0, PageFit.bottom(obscured = 75.0, fitted = 75.0, fits = false), 0.0)
    }

    @Test
    fun anEmptyOrUnlaidOutPageIsNotFitted() {
        assertFalse(PageFit.fits(contentPx = 0, viewPx = 2400, topPx = 0, obscuredBottomPx = 0))
        assertFalse(PageFit.fits(contentPx = 2000, viewPx = 0, topPx = 0, obscuredBottomPx = 0))
    }
}
