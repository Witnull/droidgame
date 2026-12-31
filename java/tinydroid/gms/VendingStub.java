package tinydroid.gms;

import android.os.Binder;
import android.os.Bundle;
import android.os.Handler;
import android.os.IBinder;
import android.os.Looper;
import android.os.Parcel;
import android.os.Parcelable;
import android.os.RemoteException;
import java.util.ArrayList;
import java.util.Collections;

/**
 * In-process Play Store / Play Core stubs (modeled on microG vending-app):
 * - InAppBillingService (clean BILLING_UNAVAILABLE + non-null empty purchase lists)
 * - InstallReferrerService (neutral organic referrer, zero timestamps)
 * - PlayCore AssetPackService (invokes callbacks so AssetPackManager Tasks resolve)
 * - Play Licensing (ILicensingService -> LICENSED callback)
 * - PlayCore AppUpdate & InAppReview (clean no-update / no-op callbacks)
 */
public final class VendingStub {
    /** com.android.vending.billing.IInAppBillingService */
    public static final class BillingBinder extends Binder {
        private static final String DESC = "com.android.vending.billing.IInAppBillingService";
        private static final int BILLING_UNAVAILABLE = 3;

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
            reply.writeNoException();
            // isBillingSupported / isBillingSupportedExtraParams / isBillingSupportedV3+
            if (code == 1 || code == 17 || code == 18) {
                reply.writeInt(BILLING_UNAVAILABLE);
                return true;
            }
            Bundle b = new Bundle();
            b.putInt("RESPONSE_CODE", BILLING_UNAVAILABLE);
            // Provide empty lists so games that don't check RESPONSE_CODE first never NPE.
            if (code == 4 || code == 6 || code == 11 || code == 19) {
                b.putStringArrayList("INAPP_PURCHASE_ITEM_LIST", new ArrayList<>());
                b.putStringArrayList("INAPP_PURCHASE_DATA_LIST", new ArrayList<>());
                b.putStringArrayList("INAPP_DATA_SIGNATURE_LIST", new ArrayList<>());
            } else if (code == 2 || code == 8 || code == 901) {
                b.putStringArrayList("DETAILS_LIST", new ArrayList<>());
            }
            reply.writeInt(1);
            b.writeToParcel(reply, Parcelable.PARCELABLE_WRITE_RETURN_VALUE);
            return true;
        }
    }

    /** com.google.android.finsky.externalreferrer.IGetInstallReferrerService */
    public static final class ReferrerBinder extends Binder {
        private static final String DESC = "com.google.android.finsky.externalreferrer.IGetInstallReferrerService";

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
            if (code == 1) {
                Bundle b = new Bundle();
                b.putString("install_referrer", "utm_source=google-play&utm_medium=organic");
                b.putLong("referrer_click_timestamp_seconds", 0L);
                b.putLong("install_begin_timestamp_seconds", 0L);
                b.putBoolean("google_play_instant", false);
                reply.writeNoException();
                reply.writeInt(1);
                b.writeToParcel(reply, Parcelable.PARCELABLE_WRITE_RETURN_VALUE);
                return true;
            }
            reply.writeNoException();
            return true;
        }
    }

    /** com.google.android.play.core.assetpacks.protocol.IAssetModuleService */
    public static final class AssetPackBinder extends Binder {
        private static final String DESC = "com.google.android.play.core.assetpacks.protocol.IAssetModuleService";
        private static final String CB = "com.google.android.play.core.assetpacks.protocol.IAssetModuleServiceCallback";
        private final Looper looper;

        public AssetPackBinder(Looper looper) {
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
            if (code == 5) { // getSessionStates(String pkg, Bundle extra, IAssetModuleServiceCallback cb)
                data.readString();
                if (data.dataAvail() >= 4 && data.readInt() != 0) Bundle.CREATOR.createFromParcel(data);
                IBinder cb = data.readStrongBinder();
                if (cb != null) {
                    new Handler(looper).post(() -> {
                        Parcel p = Parcel.obtain();
                        Parcel r = Parcel.obtain();
                        try {
                            p.writeInterfaceToken(CB);
                            p.writeTypedList(Collections.<Bundle>emptyList());
                            cb.transact(5, p, r, IBinder.FLAG_ONEWAY); // onGetSessionStates
                        } catch (Throwable ignored) {
                        } finally {
                            p.recycle();
                            r.recycle();
                        }
                    });
                }
                return true;
            }
            if (code == 10) { // keepAlive(String pkg, Bundle extra, IAssetModuleServiceCallback cb)
                data.readString();
                if (data.dataAvail() >= 4 && data.readInt() != 0) Bundle.CREATOR.createFromParcel(data);
                IBinder cb = data.readStrongBinder();
                if (cb != null) {
                    postBundle(looper, cb, CB, 13, new Bundle()); // onKeepAlive
                }
                return true;
            }
            return true;
        }
    }

    /** com.android.vending.licensing.ILicensingService */
    public static final class LicensingBinder extends Binder {
        private static final String DESC = "com.android.vending.licensing.ILicensingService";
        private static final String CB = "com.android.vending.licensing.ILicenseResultListener";
        private final Looper looper;

        public LicensingBinder(Looper looper) {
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
            if (code == 1) { // checkLicense(long nonce, String pkg, ILicenseResultListener listener)
                data.readLong();
                data.readString();
                IBinder cb = data.readStrongBinder();
                if (cb != null) {
                    new Handler(looper).post(() -> {
                        Parcel p = Parcel.obtain();
                        Parcel r = Parcel.obtain();
                        try {
                            p.writeInterfaceToken(CB);
                            p.writeInt(0); // LICENSED
                            p.writeString("");
                            p.writeString("");
                            cb.transact(1, p, r, IBinder.FLAG_ONEWAY); // verifyLicense
                        } catch (Throwable ignored) {
                        } finally {
                            p.recycle();
                            r.recycle();
                        }
                    });
                }
                return true;
            }
            return true;
        }
    }

    /** com.google.android.play.core.appupdate.protocol.IAppUpdateService */
    public static final class AppUpdateBinder extends Binder {
        private static final String DESC = "com.google.android.play.core.appupdate.protocol.IAppUpdateService";
        private static final String CB = "com.google.android.play.core.appupdate.protocol.IAppUpdateServiceCallback";
        private final Looper looper;

        public AppUpdateBinder(Looper looper) {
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
            if (code == 2) { // requestInfo(String pkg, Bundle extra, IAppUpdateServiceCallback cb)
                data.readString();
                if (data.dataAvail() >= 4 && data.readInt() != 0) Bundle.CREATOR.createFromParcel(data);
                IBinder cb = data.readStrongBinder();
                if (cb != null) {
                    Bundle b = new Bundle();
                    b.putInt("update.availability", 1); // UPDATE_NOT_AVAILABLE
                    b.putInt("error.code", 0);
                    b.putInt("version.code", 0);
                    postBundle(looper, cb, CB, 2, b); // onRequestInfo
                }
                return true;
            }
            return true;
        }
    }

    /** com.google.android.play.core.inappreview.protocol.IInAppReviewService */
    public static final class InAppReviewBinder extends Binder {
        private static final String DESC = "com.google.android.play.core.inappreview.protocol.IInAppReviewService";
        private static final String CB = "com.google.android.play.core.inappreview.protocol.IInAppReviewServiceCallback";
        private final Looper looper;

        public InAppReviewBinder(Looper looper) {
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
            if (code == 2) { // getLaunchReviewFlowInfo(String pkg, Bundle extra, IInAppReviewServiceCallback cb)
                data.readString();
                if (data.dataAvail() >= 4 && data.readInt() != 0) Bundle.CREATOR.createFromParcel(data);
                IBinder cb = data.readStrongBinder();
                if (cb != null) {
                    postBundle(looper, cb, CB, 2, new Bundle());
                }
                return true;
            }
            return true;
        }
    }

    private static void postBundle(Looper looper, IBinder cb, String iface, int txCode, Bundle bundle) {
        new Handler(looper).post(() -> {
            Parcel p = Parcel.obtain();
            Parcel r = Parcel.obtain();
            try {
                p.writeInterfaceToken(iface);
                p.writeInt(1);
                bundle.writeToParcel(p, 0);
                cb.transact(txCode, p, r, IBinder.FLAG_ONEWAY);
            } catch (Throwable ignored) {
            } finally {
                p.recycle();
                r.recycle();
            }
        });
    }
}
