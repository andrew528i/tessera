package dev.panzer.tessera

import dev.panzer.tessera.autofill.Form
import org.junit.Assert.assertEquals
import org.junit.Test

class FormLogTest {
    @Test
    fun aFieldIsDescribedByItsCodeAndNeverByWhatThePageSays() {
        val described = Form.markup(
            "input",
            listOf(
                "type" to "email",
                "autocomplete" to "section-login username",
                "name" to "user_4417",
                "id" to "Anna Smith, Main Street",
                "placeholder" to "anna@example.com",
                "aria-label" to "Balance 1204.50",
                "title" to "Signed in as Anna",
                "data-user" to "anna",
                "value" to "secret",
                "maxlength" to null,
            ),
        )
        assertEquals("input[type=email, autocomplete=section-login username, name=user_####, id=other, placeholder, aria-label, title, data-user, value, maxlength=]", described)
    }
}
