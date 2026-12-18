Feature: Review older projects and duplicate checkouts
  Scenario: Find the oldest dated projects
    Given a library contains old, recent and undated projects
    When a developer chooses older projects
    Then only dated dormant projects beyond the configured threshold appear
    And the oldest observed activity comes first

  Scenario: Compare related checkouts
    Given several repositories each have multiple copies
    When a developer opens duplicates
    Then copies are grouped by shared origin
    And possible changes appear before routine comparisons
    And each copy distinguishes file writes from commits

  Scenario: Limit review to older copies
    Given a repository has recent and older copies
    When a developer limits duplicates to older copies
    Then only the older copies remain selectable
    And the full group size remains visible

  Scenario: Review just one group
    Given the developer is comparing several groups
    When the developer selects a single group for cleanup review
    Then the review includes only the visible copies from that group
    And closing the review leaves every project unchanged
