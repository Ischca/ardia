package com.ardia.phone

internal object PageFit {
    fun fits(contentPx: Int, viewPx: Int, topPx: Int, obscuredBottomPx: Int): Boolean {
        val bands = PageBands.frame(viewPx, topPx, obscuredBottomPx)
        val unreservedPx = viewPx - bands.top - bands.bottom
        return contentPx > 0 && unreservedPx > 0 && contentPx <= unreservedPx + 1
    }

    fun bottom(obscured: Double, fitted: Double, fits: Boolean): Double = if (fits) maxOf(obscured, fitted) else obscured
}
