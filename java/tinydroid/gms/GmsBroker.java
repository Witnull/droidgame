package tinydroid.gms;

import android.os.Binder;
import android.os.Bundle;
import android.os.Handler;
import android.os.IBinder;
import android.os.Looper;
import android.os.Parcel;
import android.os.RemoteException;
import android.os.SystemProperties;

/**
 * In-process IGmsServiceBroker router modeled on microG play-services-base.
 * Decodes GetServiceRequest.serviceId and dispatches to lean, telemetry-free stubs,
 * or returns immediate ConnectionResult errors so games never hang waiting on GMS.
 */
public final class GmsBroker extends Binder {
    private static final String BROKER = "com.google.android.gms.common.internal.IGmsServiceBroker";
    private static final String CALLBACK = "com.google.android.gms.common.internal.IGmsCallbacks";

    // ConnectionResult / CommonStatusCodes
    public static final int SUCCESS = 0;
    public static final int SIGN_IN_REQUIRED = 4;
    public static final int API_UNAVAILABLE = 16;

    // GmsService IDs (from Google Play Services / microG GmsService)
    public static final int SERVICE_GAMES = 1;
    public static final int SERVICE_AUTH = 16;
    public static final int SERVICE_LOCATION = 23;
    public static final int SERVICE_ACTIVITY_RECOGNITION = 26;
    public static final int SERVICE_CLEARCUT = 40;
    public static final int SERVICE_USAGE_REPORTING = 41;
    public static final int SERVICE_SAFETY_NET = 45;
    public static final int SERVICE_CONTEXT_MANAGER = 47;
    public static final int SERVICE_PHENOTYPE = 51;
    public static final int SERVICE_AUTH_SIGN_IN = 91;
    public static final int SERVICE_MEASUREMENT = 93;
    public static final int SERVICE_PSEUDONYMOUS_ID = 166;
    public static final int SERVICE_GAMES_CONNECT = 190;
    public static final int SERVICE_AUTH_IDENTITY_SIGN_IN = 212;
    public static final int SERVICE_AUTH_IDENTITY_CREDENTIAL = 219;
    public static final int SERVICE_GAMES_SIGN_IN = 233;
    public static final int SERVICE_APPSET = 300;
    public static final int SERVICE_GAMES_APP_SHORTCUTS = 368;

    private final String action;
    private final Looper looper;

    public GmsBroker(String action, Looper looper) {
        this.action = action;
        this.looper = looper;
    }

    @Override
    public String getInterfaceDescriptor() {
        return BROKER;
    }

    public static boolean gamesGuestEnabled() {
        return !"0".equals(SystemProperties.get("tinydroid.gms.games_guest"));
    }

    @Override
    protected boolean onTransact(int code, Parcel data, Parcel reply, int flags) throws RemoteException {
        if (code == INTERFACE_TRANSACTION) {
            reply.writeString(BROKER);
            return true;
        }
        data.enforceInterface(BROKER);
        if (code == 46) { // getService(IGmsCallbacks, GetServiceRequest)
            IBinder cb = data.readStrongBinder();
            SafeParcel.ServiceRequest req = null;
            if (data.dataAvail() >= 4 && data.readInt() != 0) {
                try {
                    req = SafeParcel.readServiceRequest(data);
                } catch (Throwable ignored) {
                }
            }
            reply.writeNoException();
            if (cb != null) {
                int sid = req != null ? req.serviceId : inferServiceId(action);
                String pkg = req != null ? req.callingPackage : null;
                dispatch(cb, sid, pkg);
            }
            return true;
        }
        reply.writeNoException();
        return true;
    }

    private void dispatch(IBinder cb, int serviceId, String callingPackage) {
        final int status;
        final IBinder service;

        switch (serviceId) {
            // Play Games Services
            case SERVICE_GAMES:
            case SERVICE_GAMES_CONNECT:
            case SERVICE_GAMES_SIGN_IN:
            case SERVICE_GAMES_APP_SHORTCUTS:
                if (gamesGuestEnabled()) {
                    status = SUCCESS;
                    service = GamesStub.forService(serviceId, callingPackage, looper);
                } else {
                    status = SIGN_IN_REQUIRED;
                    service = null;
                }
                break;

            // App Set ID (zeroed / non-tracking)
            case SERVICE_APPSET:
                status = SUCCESS;
                service = new TelemetrySink.AppSetBinder(looper);
                break;

            // Telemetry / analytics / phenotype blackholes -> accept & drop
            case SERVICE_CLEARCUT:
            case SERVICE_MEASUREMENT:
            case SERVICE_USAGE_REPORTING:
            case SERVICE_PHENOTYPE:
            case SERVICE_PSEUDONYMOUS_ID:
                status = SUCCESS;
                service = new TelemetrySink.NoOpBinder(serviceId, looper);
                break;

            // Location & sensors -> explicitly unavailable (never leak or hang)
            case SERVICE_LOCATION:
            case SERVICE_ACTIVITY_RECOGNITION:
            case SERVICE_CONTEXT_MANAGER:
                status = API_UNAVAILABLE;
                service = null;
                break;

            // Google Sign-In / Auth -> report sign-in required so games fall back cleanly
            case SERVICE_AUTH:
            case SERVICE_AUTH_SIGN_IN:
            case SERVICE_AUTH_IDENTITY_SIGN_IN:
            case SERVICE_AUTH_IDENTITY_CREDENTIAL:
                status = SIGN_IN_REQUIRED;
                service = null;
                break;

            // SafetyNet / everything else -> cleanly unavailable
            case SERVICE_SAFETY_NET:
            default:
                status = API_UNAVAILABLE;
                service = null;
                break;
        }

        postComplete(cb, status, service, null);
    }

    private void postComplete(IBinder cb, int statusCode, IBinder service, Bundle bundle) {
        new Handler(looper).post(() -> {
            Parcel p = Parcel.obtain();
            Parcel r = Parcel.obtain();
            try {
                p.writeInterfaceToken(CALLBACK);
                p.writeInt(statusCode);
                p.writeStrongBinder(service);
                if (bundle != null) {
                    p.writeInt(1);
                    bundle.writeToParcel(p, 0);
                } else {
                    p.writeInt(0);
                }
                cb.transact(1, p, r, 0); // onPostInitComplete
            } catch (Throwable ignored) {
            } finally {
                p.recycle();
                r.recycle();
            }
        });
    }

    private static int inferServiceId(String act) {
        if (act == null) return -1;
        if (act.contains(".games.internal.connect.")) return SERVICE_GAMES_CONNECT;
        if (act.contains(".games.internal.signin.")) return SERVICE_GAMES_SIGN_IN;
        if (act.contains(".games.internal.v2.appshortcuts.")) return SERVICE_GAMES_APP_SHORTCUTS;
        if (act.contains(".games.")) return SERVICE_GAMES;
        if (act.contains(".appset.")) return SERVICE_APPSET;
        if (act.contains(".clearcut.")) return SERVICE_CLEARCUT;
        if (act.contains(".measurement.")) return SERVICE_MEASUREMENT;
        if (act.contains(".usagereporting.")) return SERVICE_USAGE_REPORTING;
        if (act.contains(".phenotype.")) return SERVICE_PHENOTYPE;
        if (act.contains(".pseudonymous.")) return SERVICE_PSEUDONYMOUS_ID;
        if (act.contains("location") || act.contains("Location")) return SERVICE_LOCATION;
        if (act.contains(".auth.")) return SERVICE_AUTH_SIGN_IN;
        if (act.contains(".safetynet.")) return SERVICE_SAFETY_NET;
        return -1;
    }
}
