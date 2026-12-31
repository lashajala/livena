package ge.transcribe

import android.content.Context
import android.content.res.Configuration
import java.util.Locale

/** The language of the app's own words: the phone's, until the user picks one with the button in the app. */
object Lang {
    private fun saved(context: Context) = context.getSharedPreferences("app", Context.MODE_PRIVATE)

    fun choose(context: Context, tag: String) = saved(context).edit().putString("language", tag).apply()

    /** Only the language, to lay over the phone's configuration. Null: nothing was picked. */
    fun override(context: Context): Configuration? =
        saved(context).getString("language", null)?.let { Configuration().apply { setLocale(Locale.forLanguageTag(it)) } }

    fun wrap(context: Context): Context = override(context)?.let(context::createConfigurationContext) ?: context
}
