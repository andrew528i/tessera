package dev.panzer.tessera;

import android.app.Activity;
import android.credentials.CreateCredentialException;
import android.credentials.CreateCredentialRequest;
import android.credentials.CreateCredentialResponse;
import android.credentials.CredentialManager;
import android.credentials.CredentialOption;
import android.credentials.GetCredentialException;
import android.credentials.GetCredentialRequest;
import android.credentials.GetCredentialResponse;
import android.os.Bundle;
import android.os.CancellationSignal;
import android.os.OutcomeReceiver;
import android.widget.TextView;
import org.json.JSONArray;
import org.json.JSONException;
import org.json.JSONObject;

public class CredentialCallerActivity extends Activity {
    private static final String PASSWORD_TYPE = "android.credentials.TYPE_PASSWORD_CREDENTIAL";
    private static final String ID = "androidx.credentials.BUNDLE_KEY_ID";
    private static final String PASSWORD = "androidx.credentials.BUNDLE_KEY_PASSWORD";
    private static final String PUBLIC_KEY_TYPE = "androidx.credentials.TYPE_PUBLIC_KEY_CREDENTIAL";
    private static final String SUBTYPE = "androidx.credentials.BUNDLE_KEY_SUBTYPE";
    private static final String REQUEST_JSON = "androidx.credentials.BUNDLE_KEY_REQUEST_JSON";
    private static final String DISPLAY_INFO = "androidx.credentials.BUNDLE_KEY_REQUEST_DISPLAY_INFO";
    private static final String USER_ID = "androidx.credentials.BUNDLE_KEY_USER_ID";
    private static final String USER_DISPLAY_NAME = "androidx.credentials.BUNDLE_KEY_USER_DISPLAY_NAME";
    private static final String REGISTRATION = "androidx.credentials.BUNDLE_KEY_REGISTRATION_RESPONSE_JSON";
    private static final String AUTHENTICATION = "androidx.credentials.BUNDLE_KEY_AUTHENTICATION_RESPONSE_JSON";

    private TextView result;

    @Override
    protected void onCreate(Bundle savedInstanceState) {
        super.onCreate(savedInstanceState);
        result = new TextView(this);
        result.setText("result: waiting");
        setContentView(result);
        CredentialManager manager = getSystemService(CredentialManager.class);
        String action = getIntent().getStringExtra("action");
        if ("passkey-create".equals(action) || "passkey-get".equals(action)) {
            try {
                passkey(manager, action);
            } catch (JSONException error) {
                result.setText("result: failed " + error.getMessage());
            }
        } else if ("save".equals(action)) {
            Bundle data = new Bundle();
            data.putString(ID, getIntent().getStringExtra("username"));
            data.putString(PASSWORD, getIntent().getStringExtra("password"));
            CreateCredentialRequest request = new CreateCredentialRequest.Builder(PASSWORD_TYPE, data, new Bundle())
                .setAlwaysSendAppInfoToProvider(true)
                .build();
            manager.createCredential(this, request, new CancellationSignal(), getMainExecutor(),
                new OutcomeReceiver<CreateCredentialResponse, CreateCredentialException>() {
                    @Override
                    public void onResult(CreateCredentialResponse response) {
                        result.setText("result: saved");
                    }

                    @Override
                    public void onError(CreateCredentialException error) {
                        result.setText("result: failed " + error.getType());
                    }
                });
        } else {
            CredentialOption option = new CredentialOption.Builder(PASSWORD_TYPE, new Bundle(), new Bundle()).build();
            GetCredentialRequest request = new GetCredentialRequest.Builder(new Bundle()).addCredentialOption(option).build();
            manager.getCredential(this, request, new CancellationSignal(), getMainExecutor(),
                new OutcomeReceiver<GetCredentialResponse, GetCredentialException>() {
                    @Override
                    public void onResult(GetCredentialResponse response) {
                        Bundle data = response.getCredential().getData();
                        result.setText("result: " + data.getString(ID) + "/" + data.getString(PASSWORD));
                    }

                    @Override
                    public void onError(GetCredentialException error) {
                        result.setText("result: failed " + error.getType());
                    }
                });
        }
    }

    private void passkey(CredentialManager manager, String action) throws JSONException {
        String rp = getIntent().getStringExtra("rp");
        String name = getIntent().getStringExtra("username");
        String challenge = getIntent().getStringExtra("challenge");
        Bundle data = new Bundle();
        if ("passkey-create".equals(action)) {
            JSONObject request = new JSONObject()
                .put("rp", new JSONObject().put("id", rp).put("name", "Test shop"))
                .put("user", new JSONObject().put("id", getIntent().getStringExtra("user")).put("name", name).put("displayName", name))
                .put("challenge", challenge)
                .put("pubKeyCredParams", new JSONArray().put(new JSONObject().put("type", "public-key").put("alg", -7)))
                .put("authenticatorSelection", new JSONObject().put("residentKey", "required").put("userVerification", "required"));
            data.putString(SUBTYPE, "androidx.credentials.BUNDLE_VALUE_SUBTYPE_CREATE_PUBLIC_KEY_CREDENTIAL_REQUEST");
            data.putString(REQUEST_JSON, request.toString());
            Bundle display = new Bundle();
            display.putCharSequence(USER_ID, name);
            display.putCharSequence(USER_DISPLAY_NAME, name);
            data.putBundle(DISPLAY_INFO, display);
            CreateCredentialRequest create = new CreateCredentialRequest.Builder(PUBLIC_KEY_TYPE, data, data)
                .setAlwaysSendAppInfoToProvider(true)
                .build();
            manager.createCredential(this, create, new CancellationSignal(), getMainExecutor(),
                new OutcomeReceiver<CreateCredentialResponse, CreateCredentialException>() {
                    @Override
                    public void onResult(CreateCredentialResponse response) {
                        result.setText("result: " + response.getData().getString(REGISTRATION));
                    }

                    @Override
                    public void onError(CreateCredentialException error) {
                        result.setText("result: failed " + error.getType());
                    }
                });
            return;
        }
        JSONObject request = new JSONObject().put("rpId", rp).put("challenge", challenge).put("userVerification", "required");
        data.putString(SUBTYPE, "androidx.credentials.BUNDLE_VALUE_SUBTYPE_GET_PUBLIC_KEY_CREDENTIAL_OPTION");
        data.putString(REQUEST_JSON, request.toString());
        CredentialOption option = new CredentialOption.Builder(PUBLIC_KEY_TYPE, data, data).build();
        GetCredentialRequest get = new GetCredentialRequest.Builder(new Bundle()).addCredentialOption(option).build();
        manager.getCredential(this, get, new CancellationSignal(), getMainExecutor(),
            new OutcomeReceiver<GetCredentialResponse, GetCredentialException>() {
                @Override
                public void onResult(GetCredentialResponse response) {
                    result.setText("result: " + response.getCredential().getData().getString(AUTHENTICATION));
                }

                @Override
                public void onError(GetCredentialException error) {
                    result.setText("result: failed " + error.getType());
                }
            });
    }
}
