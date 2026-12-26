package dev.panzer.tessera;

import android.app.Activity;
import android.content.Intent;
import android.os.Bundle;
import android.text.Editable;
import android.text.InputFilter;
import android.text.InputType;
import android.text.TextWatcher;
import android.view.View;
import android.view.autofill.AutofillManager;
import android.widget.Button;
import android.widget.EditText;
import android.widget.LinearLayout;
import android.widget.ScrollView;
import android.widget.TextView;

public class LoginFormActivity extends Activity {
    @Override
    protected void onCreate(Bundle savedInstanceState) {
        super.onCreate(savedInstanceState);
        EditText username = new EditText(this);
        username.setHint("Username");
        username.setAutofillHints(View.AUTOFILL_HINT_USERNAME);
        username.setInputType(InputType.TYPE_CLASS_TEXT | InputType.TYPE_TEXT_VARIATION_EMAIL_ADDRESS);
        EditText name = new EditText(this);
        name.setHint("First name");
        name.setInputType(InputType.TYPE_CLASS_TEXT | InputType.TYPE_TEXT_VARIATION_PERSON_NAME | InputType.TYPE_TEXT_FLAG_CAP_WORDS);
        EditText phone = new EditText(this);
        phone.setHint("Phone");
        phone.setInputType(InputType.TYPE_CLASS_PHONE);
        EditText dial = new EditText(this);
        dial.setHint("Dial");
        dial.setInputType(InputType.TYPE_CLASS_PHONE);
        EditText password = new EditText(this);
        password.setHint("Password");
        password.setAutofillHints(View.AUTOFILL_HINT_PASSWORD);
        password.setInputType(InputType.TYPE_CLASS_TEXT | InputType.TYPE_TEXT_VARIATION_PASSWORD);
        EditText confirm = new EditText(this);
        confirm.setHint("Repeat password");
        confirm.setInputType(InputType.TYPE_CLASS_TEXT | InputType.TYPE_TEXT_VARIATION_PASSWORD);
        EditText current = new EditText(this);
        current.setHint("Current password");
        current.setInputType(InputType.TYPE_CLASS_TEXT | InputType.TYPE_TEXT_VARIATION_PASSWORD);
        EditText code = new EditText(this);
        code.setHint("Verification code");
        code.setInputType(InputType.TYPE_CLASS_NUMBER);
        EditText number = new EditText(this);
        number.setHint("Card number");
        number.setInputType(InputType.TYPE_CLASS_NUMBER);
        EditText holder = new EditText(this);
        holder.setHint("Name on card");
        holder.setInputType(InputType.TYPE_CLASS_TEXT | InputType.TYPE_TEXT_VARIATION_PERSON_NAME);
        EditText expiry = new EditText(this);
        expiry.setHint("MM/YY");
        expiry.setInputType(InputType.TYPE_CLASS_DATETIME);
        EditText month = new EditText(this);
        month.setHint("Expiry month");
        month.setInputType(InputType.TYPE_CLASS_NUMBER);
        month.setFilters(new InputFilter[] { new InputFilter.LengthFilter(2) });
        EditText year = new EditText(this);
        year.setHint("Expiry year");
        year.setInputType(InputType.TYPE_CLASS_NUMBER);
        year.setFilters(new InputFilter[] { new InputFilter.LengthFilter(2) });
        EditText cvc = new EditText(this);
        cvc.setHint("CVV");
        cvc.setInputType(InputType.TYPE_CLASS_NUMBER | InputType.TYPE_NUMBER_VARIATION_PASSWORD);
        boolean hinted = getIntent().getStringExtra("fields") != null && getIntent().getStringExtra("fields").contains("billhints");
        EditText billName = billing(hinted ? "Full name" : "Name", View.AUTOFILL_HINT_NAME, InputType.TYPE_TEXT_VARIATION_PERSON_NAME, hinted);
        EditText billEmail = billing("Email", View.AUTOFILL_HINT_EMAIL_ADDRESS, InputType.TYPE_TEXT_VARIATION_EMAIL_ADDRESS, hinted);
        EditText billPhone = billing("Phone number", View.AUTOFILL_HINT_PHONE, 0, hinted);
        billPhone.setInputType(InputType.TYPE_CLASS_PHONE);
        EditText billStreet = billing("Street address", View.AUTOFILL_HINT_POSTAL_ADDRESS, InputType.TYPE_TEXT_VARIATION_POSTAL_ADDRESS, hinted);
        EditText billSuite = billing("Apartment, suite", null, InputType.TYPE_TEXT_VARIATION_POSTAL_ADDRESS, false);
        EditText billCity = billing("City", null, 0, false);
        EditText billState = billing("State", null, 0, false);
        EditText billZip = billing(hinted ? "Postal code" : "ZIP code", View.AUTOFILL_HINT_POSTAL_CODE, 0, hinted);
        EditText billCountry = billing("Country", null, 0, false);
        EditText[] bill = new EditText[] { billName, billEmail, billPhone, billStreet, billSuite, billCity, billState, billZip, billCountry };
        TextView shipHeading = new TextView(this);
        shipHeading.setText("Delivery address");
        EditText[] ship = new EditText[] { billing("Shipping address", null, InputType.TYPE_TEXT_VARIATION_POSTAL_ADDRESS, false), billing("Delivery city", null, 0, false), billing("Shipping ZIP", null, 0, false) };
        String fields = getIntent().getStringExtra("fields");
        if (fields == null) fields = "username,password";
        EditText[] boxes = new EditText[6];
        LinearLayout row = new LinearLayout(this);
        row.setOrientation(LinearLayout.HORIZONTAL);
        boolean zoom = fields.contains("zoom");
        for (int index = 0; index < boxes.length; index++) {
            boxes[index] = new EditText(this);
            boxes[index].setInputType(InputType.TYPE_CLASS_NUMBER);
            boxes[index].setFilters(new InputFilter[] { new InputFilter.LengthFilter(1) });
            boxes[index].setContentDescription(zoom ? (index == 0 ? "Enter your PIN code" : "Digit " + (index + 1) + " of 6") : "Digit " + (index + 1));
            row.addView(boxes[index], new LinearLayout.LayoutParams(0, LinearLayout.LayoutParams.WRAP_CONTENT, 1));
        }
        TextView echo = new TextView(this);
        echo.setText("filled: ///");
        echo.setOnClickListener(view -> getSystemService(AutofillManager.class).requestAutofill(password));
        TextWatcher watcher = new TextWatcher() {
            @Override
            public void beforeTextChanged(CharSequence text, int start, int count, int after) {
            }

            @Override
            public void onTextChanged(CharSequence text, int start, int before, int count) {
            }

            @Override
            public void afterTextChanged(Editable text) {
                StringBuilder digits = new StringBuilder();
                for (EditText box : boxes) digits.append(box.getText());
                String repeated = confirm.getText().length() > 0 ? "/" + confirm.getText() : "";
                String old = current.getText().length() > 0 ? " current=" + current.getText() : "";
                String card = number.getText().length() > 0 ? " card=" + number.getText() + "/" + holder.getText() + "/" + expiry.getText() + "/" + month.getText() + "/" + year.getText() + "/" + cvc.getText() : "";
                StringBuilder billed = new StringBuilder();
                for (EditText field : bill) billed.append(billed.length() == 0 ? "" : "|").append(field.getText());
                String address = billed.toString().replace("|", "").isEmpty() ? "" : " bill=" + billed;
                StringBuilder shipped = new StringBuilder();
                for (EditText field : ship) shipped.append(field.getText());
                if (shipped.length() > 0) address += " ship=" + shipped;
                echo.setText("filled: " + username.getText() + "/" + password.getText() + "/" + code.getText() + "/" + digits + repeated + old + card + address);
            }
        };
        username.addTextChangedListener(watcher);
        password.addTextChangedListener(watcher);
        confirm.addTextChangedListener(watcher);
        current.addTextChangedListener(watcher);
        code.addTextChangedListener(watcher);
        for (EditText box : boxes) box.addTextChangedListener(watcher);
        for (EditText field : new EditText[] { number, holder, expiry, month, year, cvc }) field.addTextChangedListener(watcher);
        for (EditText field : bill) field.addTextChangedListener(watcher);
        for (EditText field : ship) field.addTextChangedListener(watcher);
        Button submit = new Button(this);
        submit.setText("Sign in");
        submit.setAllCaps(false);
        String next = getIntent().getStringExtra("next");
        boolean morph = fields.contains("morph");
        submit.setOnClickListener(view -> {
            if (morph) {
                username.setText("");
                username.setAutofillHints((String[]) null);
                username.setInputType(InputType.TYPE_CLASS_NUMBER);
                username.setHint("Verification code");
                return;
            }
            getSystemService(AutofillManager.class).commit();
            if (next != null) startActivity(new Intent(this, LoginFormActivity.class).putExtra("fields", next));
        });
        LinearLayout layout = new LinearLayout(this);
        layout.setOrientation(LinearLayout.VERTICAL);
        layout.setPadding(48, 1000, 48, 48);
        if (fields.contains("contact")) {
            layout.addView(name);
            layout.addView(phone);
        }
        if (fields.contains("username")) layout.addView(username);
        if (fields.contains("dialer")) layout.addView(dial);
        if (fields.contains("current")) {
            password.setHint("New password");
            layout.addView(current);
        }
        if (fields.contains("lone")) {
            if (fields.contains("loyalty")) number.setHint("Loyalty card number");
            layout.addView(number);
        }
        if (fields.contains("pin")) {
            password.setHint("PIN");
            password.setAutofillHints((String[]) null);
            password.setInputType(InputType.TYPE_CLASS_NUMBER | InputType.TYPE_NUMBER_VARIATION_PASSWORD);
        }
        if (fields.contains("password") || fields.contains("pin")) layout.addView(password);
        if (fields.contains("confirm")) layout.addView(confirm);
        if (fields.contains("code")) layout.addView(code);
        if (fields.contains("boxes")) layout.addView(row);
        if (fields.contains("card")) {
            layout.addView(number);
            if (fields.contains("cardhints")) {
                number.setAutofillHints(View.AUTOFILL_HINT_CREDIT_CARD_NUMBER);
                expiry.setAutofillHints(View.AUTOFILL_HINT_CREDIT_CARD_EXPIRATION_DATE);
                cvc.setAutofillHints(View.AUTOFILL_HINT_CREDIT_CARD_SECURITY_CODE);
                layout.addView(holder);
                layout.addView(expiry);
            } else {
                layout.addView(month);
                layout.addView(year);
            }
            layout.addView(cvc);
            if (fields.contains("bill")) {
                for (EditText field : bill) layout.addView(field);
            }
            if (fields.contains("shipwords")) {
                layout.addView(shipHeading);
                for (EditText field : ship) layout.addView(field);
            }
        }
        layout.addView(submit);
        if (fields.contains("bill")) {
            layout.addView(echo, 0);
        } else {
            layout.addView(echo);
        }
        if (fields.contains("bill")) {
            ScrollView scroll = new ScrollView(this);
            scroll.addView(layout);
            setContentView(scroll);
        } else {
            setContentView(layout);
        }
    }

    private EditText billing(String label, String hint, int variation, boolean hinted) {
        EditText field = new EditText(this);
        field.setHint(label);
        field.setInputType(InputType.TYPE_CLASS_TEXT | variation);
        if (hinted && hint != null) field.setAutofillHints(hint);
        return field;
    }
}
