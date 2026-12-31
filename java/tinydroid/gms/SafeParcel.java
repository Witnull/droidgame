package tinydroid.gms;

import android.os.Bundle;
import android.os.IBinder;
import android.os.Parcel;

/**
 * Minimal SafeParcel wire-format reader/writer matching Google Play Services / microG SafeParcelUtil.
 * Zero external dependencies; used by in-process GMS Binder stubs.
 */
public final class SafeParcel {
    public static final int OBJECT_HEADER = 0x4f45;

    /** Parsed subset of com.google.android.gms.common.internal.GetServiceRequest. */
    public static final class ServiceRequest {
        public int version;
        public int serviceId = -1;
        public int gmsVersion;
        public String callingPackage;
        public Bundle extraArgs;
    }

    /** Begin writing a SafeParcelable object; pass the returned position to finishObject(). */
    public static int beginObject(Parcel p) {
        p.writeInt(0xffff0000 | OBJECT_HEADER);
        int pos = p.dataPosition();
        p.writeInt(0);
        return pos;
    }

    /** Finish writing a SafeParcelable object started by beginObject(). */
    public static void finishObject(Parcel p, int startPos) {
        int end = p.dataPosition();
        p.setDataPosition(startPos);
        p.writeInt(end - startPos - 4);
        p.setDataPosition(end);
    }

    public static void writeInt(Parcel p, int fieldId, int value) {
        p.writeInt((4 << 16) | (fieldId & 0xffff));
        p.writeInt(value);
    }

    public static void writeLong(Parcel p, int fieldId, long value) {
        p.writeInt((8 << 16) | (fieldId & 0xffff));
        p.writeLong(value);
    }

    public static void writeBoolean(Parcel p, int fieldId, boolean value) {
        writeInt(p, fieldId, value ? 1 : 0);
    }

    public static void writeString(Parcel p, int fieldId, String value) {
        if (value == null) return;
        p.writeInt(0xffff0000 | (fieldId & 0xffff));
        int pos = p.dataPosition();
        p.writeInt(0);
        p.writeString(value);
        finishObject(p, pos);
    }

    public static void writeBundle(Parcel p, int fieldId, Bundle value) {
        if (value == null) return;
        p.writeInt(0xffff0000 | (fieldId & 0xffff));
        int pos = p.dataPosition();
        p.writeInt(0);
        p.writeBundle(value);
        finishObject(p, pos);
    }

    public static void writeBinder(Parcel p, int fieldId, IBinder value) {
        if (value == null) return;
        p.writeInt(0xffff0000 | (fieldId & 0xffff));
        int pos = p.dataPosition();
        p.writeInt(0);
        p.writeStrongBinder(value);
        finishObject(p, pos);
    }

    /** Write com.google.android.gms.common.api.Status as a SafeParcelable. */
    public static void writeStatus(Parcel p, int statusCode, String message) {
        int start = beginObject(p);
        writeInt(p, 1, statusCode);
        if (message != null) writeString(p, 2, message);
        writeInt(p, 1000, 1);
        finishObject(p, start);
    }

    /** Write com.google.android.gms.appset.zzc (AppSetIdInfo) as a SafeParcelable. */
    public static void writeAppSetId(Parcel p, String id, int scope) {
        int start = beginObject(p);
        writeString(p, 1, id);
        writeInt(p, 2, scope);
        finishObject(p, start);
    }

    /** Read header size for a SafeParcel object or field. */
    public static int readSize(Parcel p, int header) {
        int size = (header >>> 16) & 0xffff;
        return size != 0xffff ? size : p.readInt();
    }

    /** Skip a SafeParcelable object at the current Parcel position (if valid). */
    public static void skipObject(Parcel p) {
        if (p.dataAvail() < 4) return;
        int header = p.readInt();
        if ((header & 0xffff) != OBJECT_HEADER) return;
        int size = readSize(p, header);
        if (size > 0 && size <= p.dataAvail()) {
            p.setDataPosition(p.dataPosition() + size);
        }
    }

    /** Read com.google.android.gms.common.internal.GetServiceRequest from a Parcel. */
    public static ServiceRequest readServiceRequest(Parcel p) {
        ServiceRequest req = new ServiceRequest();
        if (p.dataAvail() < 4) return req;
        int objHeader = p.readInt();
        if ((objHeader & 0xffff) != OBJECT_HEADER) return req;
        int objSize = readSize(p, objHeader);
        int end = p.dataPosition() + Math.max(0, Math.min(objSize, p.dataAvail()));
        while (p.dataPosition() < end && p.dataAvail() >= 4) {
            int fieldHeader = p.readInt();
            int fieldId = fieldHeader & 0xffff;
            int fieldSize = readSize(p, fieldHeader);
            int next = p.dataPosition() + Math.max(0, Math.min(fieldSize, end - p.dataPosition()));
            switch (fieldId) {
                case 1:
                    if (fieldSize >= 4) req.version = p.readInt();
                    break;
                case 2:
                    if (fieldSize >= 4) req.serviceId = p.readInt();
                    break;
                case 3:
                    if (fieldSize >= 4) req.gmsVersion = p.readInt();
                    break;
                case 4:
                    req.callingPackage = p.readString();
                    break;
                case 7:
                    try { req.extraArgs = p.readBundle(SafeParcel.class.getClassLoader()); } catch (Throwable ignored) { }
                    break;
                default:
                    break;
            }
            p.setDataPosition(next);
        }
        p.setDataPosition(end);
        return req;
    }
}
