package tinydroid.gms;

import android.os.Binder;
import android.os.Bundle;
import android.os.Handler;
import android.os.IBinder;
import android.os.Looper;
import android.os.Parcel;
import android.os.Parcelable;
import android.os.RemoteException;

/**
 * Offline guest stub for Google Play Games Services (modeled on microG play-services-games).
 * Allows games that check Play Games on launch to proceed cleanly without a Google account
 * or network telemetry. Disable guest mode with `setprop tinydroid.gms.games_guest 0`.
 */
public final class GamesStub {
    public static final String GUEST_PLAYER_ID = "g00000000000000000001";
    public static final String GUEST_ACCOUNT = "guest@tinydroid.local";

    public static IBinder forService(int serviceId, String callingPackage, Looper looper) {
        if (serviceId == GmsBroker.SERVICE_GAMES_CONNECT) {
            return new ConnectBinder("com.google.android.gms.games.internal.connect.IGamesConnectService", looper);
        }
        if (serviceId == GmsBroker.SERVICE_GAMES_SIGN_IN) {
            return new ConnectBinder("com.google.android.gms.games.internal.signin.IGamesSignInService", looper);
        }
        if (serviceId == GmsBroker.SERVICE_GAMES_APP_SHORTCUTS) {
            return new ConnectBinder("com.google.android.gms.games.internal.v2.appshortcuts.IAppShortcutsService", looper);
        }
        return new GamesServiceBinder(callingPackage, looper);
    }

    /** com.google.android.gms.games.internal.IGamesService */
    private static final class GamesServiceBinder extends Binder {
        private static final String DESC = "com.google.android.gms.games.internal.IGamesService";
        private final String appId;
        private final Looper looper;

        GamesServiceBinder(String callingPackage, Looper looper) {
            this.appId = callingPackage != null ? callingPackage : "0";
            this.looper = looper;
        }

        @Override
        public String getInterfaceDescriptor() {
            return DESC;
        }

        @Override
        protected boolean onTransact(int code, Parcel data, Parcel reply, int flags) throws RemoteException {
            if (code == INTERFACE_TRANSACTION) {
                reply.writeString(DESC);
                return true;
            }
            data.enforceInterface(DESC);
            switch (code) {
                case 5001: // getConnectionHint() -> empty Bundle
                    reply.writeNoException();
                    reply.writeInt(1);
                    new Bundle().writeToParcel(reply, Parcelable.PARCELABLE_WRITE_RETURN_VALUE);
                    return true;
                case 5002: // getAppId()
                    reply.writeNoException();
                    reply.writeString(appId);
                    return true;
                case 5003: // getCurrentAccountName()
                    reply.writeNoException();
                    reply.writeString(GUEST_ACCOUNT);
                    return true;
                case 5004: // getCurrentPlayerId()
                    reply.writeNoException();
                    reply.writeString(GUEST_PLAYER_ID);
                    return true;
                case 5005: // setGravityForPopups(int)
                case 5006: // setPopupLocationInfo(IBinder, Bundle)
                case 5007: // cancelPopups()
                case 5008: // signOut(IGamesCallbacks)
                    reply.writeNoException();
                    return true;
                case 5009: // getCurrentPlayer() -> null DataHolder (client falls back to guest id)
                    reply.writeNoException();
                    reply.writeInt(0);
                    return true;
                case 5010: // getMaxDataSize()
                case 5011: // getMaxImageSize()
                    reply.writeNoException();
                    reply.writeInt(0);
                    return true;
                default:
                    if ((flags & IBinder.FLAG_ONEWAY) == 0) {
                        reply.writeNoException();
                    }
                    return true;
            }
        }
    }

    /** Minimal stub for Play Games v2 Connect / SignIn services. */
    private static final class ConnectBinder extends Binder {
        private final String desc;
        private final Looper looper;

        ConnectBinder(String desc, Looper looper) {
            this.desc = desc;
            this.looper = looper;
        }

        @Override
        public String getInterfaceDescriptor() {
            return desc;
        }

        @Override
        protected boolean onTransact(int code, Parcel data, Parcel reply, int flags) throws RemoteException {
            if (code == INTERFACE_TRANSACTION) {
                reply.writeString(desc);
                return true;
            }
            data.enforceInterface(desc);
            if ((flags & IBinder.FLAG_ONEWAY) == 0) {
                reply.writeNoException();
            }
            return true;
        }
    }
}
