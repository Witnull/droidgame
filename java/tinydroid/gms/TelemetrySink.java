package tinydroid.gms;

import android.os.Binder;
import android.os.Bundle;
import android.os.Handler;
import android.os.IBinder;
import android.os.Looper;
import android.os.Parcel;
import android.os.RemoteException;

/**
 * Privacy-first, zero-telemetry GMS stubs:
 * - Advertising ID returns Android's opt-out zero UUID + limitAdTracking = true.
 * - App Set ID returns a non-tracking zeroed UUID with SCOPE_APP.
 * - Clearcut / Measurement / UsageReporting / Phenotype / Pseudonymous drop all payloads in memory.
 */
public final class TelemetrySink {
    public static final String ZERO_UUID = "00000000-0000-0000-0000-000000000000";

    /** com.google.android.gms.ads.identifier.internal.IAdvertisingIdService */
    public static final class AdIdBinder extends Binder {
        private static final String DESC = "com.google.android.gms.ads.identifier.internal.IAdvertisingIdService";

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
                case 1: // getId()
                    reply.writeNoException();
                    reply.writeString(ZERO_UUID);
                    return true;
                case 2: // isLimitAdTrackingEnabled(boolean)
                    reply.writeNoException();
                    reply.writeInt(1); // opt-out enabled
                    return true;
                case 6: // isAdIdFakeForDebugLogging()
                    reply.writeNoException();
                    reply.writeInt(0);
                    return true;
                default:
                    reply.writeNoException();
                    return true;
            }
        }
    }

    /** com.google.android.gms.appset.internal.IAppSetService */
    public static final class AppSetBinder extends Binder {
        private static final String DESC = "com.google.android.gms.appset.internal.IAppSetService";
        private static final String CB = "com.google.android.gms.appset.internal.IAppSetIdCallback";
        private final Looper looper;

        public AppSetBinder(Looper looper) {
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
            if (code == 1) { // getAppSetIdInfo(zza req, IAppSetIdCallback cb)
                if (data.dataAvail() >= 4 && data.readInt() != 0) {
                    SafeParcel.skipObject(data);
                }
                IBinder cb = data.readStrongBinder();
                reply.writeNoException();
                if (cb != null) {
                    new Handler(looper).post(() -> {
                        Parcel p = Parcel.obtain();
                        Parcel r = Parcel.obtain();
                        try {
                            p.writeInterfaceToken(CB);
                            p.writeInt(1);
                            SafeParcel.writeStatus(p, 0, null);
                            p.writeInt(1);
                            SafeParcel.writeAppSetId(p, ZERO_UUID, 1); // SCOPE_APP
                            cb.transact(1, p, r, IBinder.FLAG_ONEWAY);
                        } catch (Throwable ignored) {
                        } finally {
                            p.recycle();
                            r.recycle();
                        }
                    });
                }
                return true;
            }
            reply.writeNoException();
            return true;
        }
    }

    /** Blackhole sink for Clearcut, Measurement, UsageReporting, Phenotype, and PseudonymousId. */
    public static final class NoOpBinder extends Binder {
        private final int serviceId;
        private final String desc;
        private final Looper looper;

        public NoOpBinder(int serviceId, Looper looper) {
            this.serviceId = serviceId;
            this.desc = descriptorFor(serviceId);
            this.looper = looper;
        }

        @Override
        public String getInterfaceDescriptor() {
            return desc;
        }

        private static String descriptorFor(int sid) {
            switch (sid) {
                case GmsBroker.SERVICE_CLEARCUT:
                    return "com.google.android.gms.clearcut.internal.IClearcutLoggerService";
                case GmsBroker.SERVICE_MEASUREMENT:
                    return "com.google.android.gms.measurement.internal.IMeasurementService";
                case GmsBroker.SERVICE_USAGE_REPORTING:
                    return "com.google.android.gms.usagereporting.internal.IUsageReportingService";
                case GmsBroker.SERVICE_PHENOTYPE:
                    return "com.google.android.gms.phenotype.internal.IPhenotypeService";
                case GmsBroker.SERVICE_PSEUDONYMOUS_ID:
                    return "com.google.android.gms.pseudonymous.internal.IPseudonymousIdService";
                default:
                    return "com.google.android.gms.common.internal.IGmsService";
            }
        }

        @Override
        protected boolean onTransact(int code, Parcel data, Parcel reply, int flags) throws RemoteException {
            if (code == INTERFACE_TRANSACTION) {
                reply.writeString(desc);
                return true;
            }
            data.enforceInterface(desc);
            if (serviceId == GmsBroker.SERVICE_CLEARCUT && code == 1) {
                // logEvent(IClearcutLoggerCallbacks, LogEventParcelable) -> drop event & report SUCCESS
                IBinder cb = data.readStrongBinder();
                if ((flags & IBinder.FLAG_ONEWAY) == 0) reply.writeNoException();
                if (cb != null) {
                    postStatus(cb, "com.google.android.gms.clearcut.internal.IClearcutLoggerCallbacks", 1, 0);
                }
                return true;
            }
            if ((flags & IBinder.FLAG_ONEWAY) == 0) {
                reply.writeNoException();
                if (serviceId == GmsBroker.SERVICE_MEASUREMENT && code == 11) {
                    // getAppInstanceId() -> null
                    reply.writeString(null);
                } else if (serviceId == GmsBroker.SERVICE_MEASUREMENT && code == 21) {
                    // getConsentParams() -> empty Bundle
                    reply.writeInt(1);
                    new Bundle().writeToParcel(reply, ParcelableFlags.RETURN_VALUE);
                }
            }
            return true;
        }

        private void postStatus(IBinder cb, String iface, int txCode, int statusCode) {
            new Handler(looper).post(() -> {
                Parcel p = Parcel.obtain();
                Parcel r = Parcel.obtain();
                try {
                    p.writeInterfaceToken(iface);
                    p.writeInt(1);
                    SafeParcel.writeStatus(p, statusCode, null);
                    cb.transact(txCode, p, r, IBinder.FLAG_ONEWAY);
                } catch (Throwable ignored) {
                } finally {
                    p.recycle();
                    r.recycle();
                }
            });
        }
    }

    private static final class ParcelableFlags {
        static final int RETURN_VALUE = android.os.Parcelable.PARCELABLE_WRITE_RETURN_VALUE;
    }
}
