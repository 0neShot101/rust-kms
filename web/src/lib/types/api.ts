/** A machine that asked the server to activate a product. */
export interface Client {
	/** Client machine ID. */
	id: string;
	/** Name the machine reports for itself, which is not verified. */
	machine: string;
	/** Product family, such as `Windows` or `Office 2013+`. */
	application: string;
	/** Product edition. */
	product: string;
	/** License state the machine reported with its last request. */
	status: string;
	/** Address of the last request. */
	address: string;
	/** Time of the last request in ISO 8601, or an empty string. */
	lastSeen: string;
	/** Host identity the machine was given. */
	epid: string;
	/** Number of requests so far. */
	requests: number;
}

/** A product edition the server can activate. */
export interface Product {
	/** Edition name. */
	name: string;
	/** Product group, such as `Windows Server 2022`. */
	group: string;
	/** KMS protocol version its clients use. */
	protocol: number;
	/** Published KMS client setup key, or an empty string. */
	key: string;
}
