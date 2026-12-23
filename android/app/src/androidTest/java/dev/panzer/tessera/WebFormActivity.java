package dev.panzer.tessera;

import android.app.Activity;
import android.os.Bundle;
import android.webkit.JavascriptInterface;
import android.webkit.WebView;
import android.widget.LinearLayout;
import android.widget.TextView;

public class WebFormActivity extends Activity {
    private TextView echo;

    @Override
    protected void onCreate(Bundle savedInstanceState) {
        super.onCreate(savedInstanceState);
        echo = new TextView(this);
        echo.setText("web: nothing yet");
        WebView web = new WebView(this);
        web.getSettings().setJavaScriptEnabled(true);
        web.addJavascriptInterface(this, "page");
        LinearLayout layout = new LinearLayout(this);
        layout.setOrientation(LinearLayout.VERTICAL);
        layout.setPadding(24, 220, 24, 24);
        layout.addView(echo);
        layout.addView(web, new LinearLayout.LayoutParams(LinearLayout.LayoutParams.MATCH_PARENT, 0, 1));
        setContentView(layout);
        String page = getIntent().getStringExtra("page");
        String host = getIntent().getStringExtra("host");
        String email = getIntent().getStringExtra("email");
        web.loadDataWithBaseURL("https://" + (host == null ? "shop.example.com" : host) + "/", html(page == null ? "signup" : page, email == null ? "" : email), "text/html", "utf-8", null);
    }

    @JavascriptInterface
    public void report(String text) {
        runOnUiThread(() -> echo.setText("web: " + text));
    }

    private static String html(String page, String email) {
        String script = "<script>function report(){var v=[];document.querySelectorAll('input,select').forEach(function(i){v.push(i.name+'='+i.value)});"
            + "if(typeof rebuilt!='undefined')v.push('rebuilt='+rebuilt);page.report(v.join(' '))}"
            + "document.addEventListener('input',report);document.addEventListener('change',report);</script>";
        String style = "<style>body{font:22px sans-serif;padding:24px;margin-top:180px}input{display:block;font-size:22px;margin:12px 0;width:90%}"
            + ".boxes input{display:inline-block;width:40px;margin:4px}</style>";
        String body;
        switch (page) {
            case "login":
                body = "<form id=f onsubmit='return false'><input name=email type=email autocomplete=username placeholder=Email>"
                    + "<button id=next onclick=\"document.getElementById('f').innerHTML='<input name=password type=password autocomplete=current-password placeholder=Password><button>Sign in</button>';report()\">Next</button></form>";
                break;
            case "steps":
            case "replaced":
                String leave = page.equals("steps") ? "document.getElementById('f').querySelector('input').style.display='none'" : "document.getElementById('f').querySelector('input').remove()";
                body = "<form id=f onsubmit=\"this.innerHTML='<p>Account created</p>';report();return false\"><input name=email type=email autocomplete=username placeholder='Your email'>"
                    + "<button type=button onclick=\"" + leave + ";this.outerHTML='<input name=password type=password autocomplete=new-password placeholder=\\'Choose a password\\'><button>Create account</button>';report()\">Continue</button></form>";
                break;
            case "identifier":
                body = "<form id=f onsubmit=\"this.innerHTML='<p>Signed in</p>';report();return false\"><input name=email type=email autocomplete=username placeholder=Email>"
                    + "<button type=button onclick=\"document.getElementById('f').querySelector('input').style.display='none';this.outerHTML='<input name=password type=password autocomplete=current-password placeholder=Password><button>Sign in</button>';report()\">Next</button></form>";
                break;
            case "retry":
                body = "<form onsubmit=\"var p=this.querySelector('input');p.value='';this.querySelector('p').textContent='Wrong password';report();return false\">"
                    + "<input name=password type=password autocomplete=current-password placeholder=Password><p></p><button>Sign in</button></form>";
                break;
            case "passkey":
                body = "<form onsubmit='return false'><input name=email type=email autocomplete='username webauthn' placeholder=Email><button>Next</button></form>";
                break;
            case "otp":
                body = "<form onsubmit='return false'><input name=code inputmode=numeric autocomplete=one-time-code maxlength=6 placeholder='Code from SMS'><button>Confirm</button></form>";
                break;
            case "boxes":
                body = "<form class=boxes onsubmit='return false'>"
                    + "<input name=d1 inputmode=numeric maxlength=1 aria-label='Digit 1'><input name=d2 inputmode=numeric maxlength=1 aria-label='Digit 2'>"
                    + "<input name=d3 inputmode=numeric maxlength=1 aria-label='Digit 3'><input name=d4 inputmode=numeric maxlength=1 aria-label='Digit 4'>"
                    + "<input name=d5 inputmode=numeric maxlength=1 aria-label='Digit 5'><input name=d6 inputmode=numeric maxlength=1 aria-label='Digit 6'></form>";
                break;
            case "booking":
                body = "<form class=boxes onsubmit='return false'>"
                    + "<input name=code_0 type=text inputmode=numeric autocomplete=one-time-code aria-label='Enter verification code character 1 of 6'>"
                    + "<input name=code_1 type=text inputmode=numeric autocomplete=one-time-code aria-label='Enter verification code character 2 of 6'>"
                    + "<input name=code_2 type=text inputmode=numeric autocomplete=one-time-code aria-label='Enter verification code character 3 of 6'>"
                    + "<input name=code_3 type=text inputmode=numeric autocomplete=one-time-code aria-label='Enter verification code character 4 of 6'>"
                    + "<input name=code_4 type=text inputmode=numeric autocomplete=one-time-code aria-label='Enter verification code character 5 of 6'>"
                    + "<input name=code_5 type=text inputmode=numeric autocomplete=one-time-code aria-label='Enter verification code character 6 of 6'></form>";
                break;
            case "docker":
                body = "<form class=boxes onsubmit='return false'>"
                    + "<input name=code.0.code type=text maxlength=1><input name=code.1.code type=text maxlength=1>"
                    + "<input name=code.2.code type=text maxlength=1><input name=code.3.code type=text maxlength=1>"
                    + "<input name=code.4.code type=text maxlength=1><input name=code.5.code type=text maxlength=1></form>";
                break;
            case "atlassian":
                body = "<form class=boxes onsubmit='return false'>"
                    + "<input name=otp1 type=text maxlength=1 aria-label='Please enter OTP character 1'>"
                    + "<input name=otp2 type=text maxlength=1 aria-label='Please enter OTP character 2'>"
                    + "<input name=otp3 type=text maxlength=1 aria-label='Please enter OTP character 3'>"
                    + "<input name=otp4 type=text maxlength=1 aria-label='Please enter OTP character 4'>"
                    + "<input name=otp5 type=text maxlength=1 aria-label='Please enter OTP character 5'>"
                    + "<input name=otp6 type=text maxlength=1 aria-label='Please enter OTP character 6'></form>";
                break;
            case "binance":
                body = "<form onsubmit='return false'><p>Create account</p>"
                    + "<input name=email type=email autocomplete=username placeholder='Email/Phone (without country code)' aria-label='Email/Phone (without country code)'>"
                    + "<input name=password type=password autocomplete=new-password placeholder='Password' aria-label='Password'>"
                    + "<button>Create account</button></form>";
                break;
            case "bybit":
                body = "<form onsubmit='return false'>"
                    + "<input name=login type=text placeholder='Enter email/phone (without code)' aria-label='Enter email/phone (without code)'>"
                    + "<input name=password type=password autocomplete=current-password placeholder='Password' aria-label='Password'>"
                    + "<button>Log in</button></form>";
                break;
            case "tuta":
                body = "<form onsubmit='return false'><p>Tuta</p>"
                    + "<input name=username type=text autocomplete='new-password' placeholder='Username' aria-label='Username'>"
                    + "<input name=pw type=password autocomplete='new-password' placeholder='Set password' aria-label='Set password'>"
                    + "<input name=pw2 type=password autocomplete='new-password' placeholder='Repeat password' aria-label='Repeat password'>"
                    + "<button>Sign up</button></form>";
                break;
            case "figma":
                body = "<form id=f onsubmit=\"this.innerHTML='<p>Account created</p>';report();return false\"><p>Welcome to Figma</p>"
                    + "<input name=email type=email autocomplete=username placeholder=Email>"
                    + "<input name=password id=current-password type=password autocomplete=new-password placeholder=Password>"
                    + "<button>Create account</button></form>";
                break;
            case "hidden":
                body = "<form onsubmit='return false'><p>Check your email</p>"
                    + "<input name=email type=email autocomplete=username placeholder='Email' aria-label='Email'>"
                    + "<input type=hidden name=passwd>"
                    + "<input name=password type=password autocomplete=current-password style='display:none'>"
                    + "<button>Next</button></form>";
                break;
            case "checkout":
                body = "<form id=f onsubmit='return false'></form><script>var rebuilt=0;"
                    + "function render(country){var code=country=='AM'?'+374 ':'+49 ';var f=document.getElementById('f');"
                    + "f.innerHTML=\"<input name=number autocomplete=cc-number inputmode=numeric placeholder='Card number'>\""
                    + "+\"<input name=expiry autocomplete=cc-exp placeholder='MM / YY'><input name=cvc autocomplete=cc-csc placeholder=CVC>\""
                    + "+\"<h2>Billing address</h2><select name=country aria-label=Country><option value=DE>Germany</option><option value=AM>Armenia</option></select>\""
                    + "+\"<input name=first placeholder='First name'><input name=last placeholder='Last name'>\""
                    + "+\"<input name=phone type=tel aria-label='Phone number' value='\"+code+\"'><input name=city placeholder=City><button>Pay</button>\";"
                    + "var s=f.querySelector('select');s.value=country;s.addEventListener('change',function(){var c=s.value;setTimeout(function(){rebuilt++;render(c);report()},0)});"
                    + "var p=f.querySelector('[name=phone]');p.addEventListener('input',function(){if(p.value.indexOf(code)!=0)p.value=code+p.value.replace(/\\D/g,'')})}"
                    + "render('DE');</script>";
                break;
            case "masked":
                body = "<form id=f onsubmit='return false'><input name=number autocomplete=cc-number inputmode=numeric placeholder='Card number'>"
                    + "<input name=expiry autocomplete=cc-exp placeholder='MM / YY'><input name=cvc autocomplete=cc-csc placeholder=CVC>"
                    + "<h2>Billing address</h2><select name=kind aria-label='Phone type'><option>Mobile</option><option>Home</option></select>"
                    + "<input name=phone type=tel class='iti__tel-input' data-intl-tel-input-id=0 aria-label='Phone number' placeholder='+374 77 123456'><button>Pay</button></form>"
                    + "<script>var p=document.querySelector('[name=phone]');"
                    + "p.addEventListener('focus',function(){if(!p.value)p.value='+374 '});"
                    + "p.addEventListener('input',function(){p.value='+374 '+p.value.replace(/\\D/g,'')})</script>";
                break;
            default:
                body = "<form onsubmit='return false'><input name=email type=email autocomplete=email placeholder='Email' value='" + email + "'>"
                    + "<input name=password type=password autocomplete=new-password placeholder='Create a password'>"
                    + "<input name=confirm type=password autocomplete=new-password placeholder='Repeat the password'><button>Create account</button></form>";
        }
        return "<!doctype html><html><head><meta name=viewport content='width=device-width'>" + style + "</head><body>" + body + script + "</body></html>";
    }
}
