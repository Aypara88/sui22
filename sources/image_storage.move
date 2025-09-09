module image_processor::image_storage {
    use sui::object::{Self, UID};
    use sui::transfer;
    use sui::tx_context::{Self, TxContext};
    use std::string::String;
    use std::vector;
    use sui::event;

    // Storage for processed images and results
    struct ImageStorage has key {
        id: UID,
        owner: address,
        original_hash: vector<u8>,
        processed_images: vector<ProcessedImage>,
        access_permissions: vector<address>,
    }

    struct ProcessedImage has store, copy, drop {
        processing_type: u8,
        result_data: vector<u8>,
        metadata: String,
        timestamp: u64,
        quality_score: u64,
    }

    // Events
    struct ImageStored has copy, drop {
        storage_id: address,
        processing_type: u8,
        timestamp: u64,
    }

    // Create new image storage
    public entry fun create_image_storage(
        original_hash: vector<u8>,
        ctx: &mut TxContext
    ) {
        let storage = ImageStorage {
            id: object::new(ctx),
            owner: tx_context::sender(ctx),
            original_hash,
            processed_images: vector::empty(),
            access_permissions: vector::empty(),
        };
        
        transfer::transfer(storage, tx_context::sender(ctx));
    }

    // Store processed image result
    public entry fun store_processed_image(
        storage: &mut ImageStorage,
        processing_type: u8,
        result_data: vector<u8>,
        metadata: String,
        timestamp: u64,
        quality_score: u64,
        ctx: &mut TxContext
    ) {
        assert!(tx_context::sender(ctx) == storage.owner, 0);
        
        let processed_image = ProcessedImage {
            processing_type,
            result_data,
            metadata,
            timestamp,
            quality_score,
        };
        
        vector::push_back(&mut storage.processed_images, processed_image);
        
        event::emit(ImageStored {
            storage_id: object::uid_to_address(&storage.id),
            processing_type,
            timestamp,
        });
    }

    // Grant access to another address
    public entry fun grant_access(
        storage: &mut ImageStorage,
        grantee: address,
        ctx: &mut TxContext
    ) {
        assert!(tx_context::sender(ctx) == storage.owner, 0);
        vector::push_back(&mut storage.access_permissions, grantee);
    }

    // Get processed images (read-only)
    public fun get_processed_images(storage: &ImageStorage): &vector<ProcessedImage> {
        &storage.processed_images
    }
}
