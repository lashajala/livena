package ge.transcribe

import android.content.Context
import android.util.AttributeSet
import android.widget.EditText
import android.widget.ScrollView

/**
 * A box around a text field that never grows with its text: it takes the room it is given, or its minimum height when
 * the screen itself has to scroll, and the text scrolls inside.
 */
class TextBox(context: Context, attrs: AttributeSet?) : ScrollView(context, attrs) {
    /** Keeps the newest words in view, unless the user has scrolled back to read. */
    private var follow = true

    override fun onMeasure(w: Int, h: Int) = super.onMeasure(w,
        if (MeasureSpec.getMode(h) == MeasureSpec.EXACTLY) h else MeasureSpec.makeMeasureSpec(minimumHeight, MeasureSpec.EXACTLY))

    override fun onLayout(changed: Boolean, l: Int, t: Int, r: Int, b: Int) {
        val end = follow
        super.onLayout(changed, l, t, r, b)
        val text = getChildAt(0) as EditText
        // While the user types, the cursor is what must stay in view, also when the keyboard opens and the box shrinks.
        if (text.isFocused) { if (changed) post { text.bringPointIntoView(text.selectionEnd) } }
        else if (end) scrollTo(0, text.height)
    }

    override fun onScrollChanged(x: Int, y: Int, oldX: Int, oldY: Int) {
        super.onScrollChanged(x, y, oldX, oldY)
        follow = !canScrollVertically(1)
    }

    fun toEnd() { follow = true; requestLayout() }
}
