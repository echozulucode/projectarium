Feature: Ask about my catalog without delegating file changes
  As a developer using a local assistant
  I want to permit read-only access to selected roots
  So that my other projects remain private

  Scenario: Limit observations to shared roots
    Given related checkouts exist in public and private roots
    When I ask the assistant about the shared root
    Then the results include only authorized checkouts
    And no remote credentials appear

  Scenario: Review an archive through automation
    Given a project has local changes
    When I request an archive summary
    Then I learn what would be preserved
    And no archive or executable approval is created

  Scenario Outline: Refuse unauthorized operations
    Given the assistant can browse a root
    When it requests <operation>
    Then the request is refused
    And the project and catalog settings stay unchanged

    Examples:
      | operation                  |
      | permanent removal          |
      | a move to quarantine       |
      | archive creation           |
      | a restore                  |
      | an unapproved checkout     |
      | registering another root   |
